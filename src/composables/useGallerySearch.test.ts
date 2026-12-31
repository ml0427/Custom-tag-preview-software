import { vi, it, expect } from 'vitest'
import type { Item } from '../api'
import { useGalleryData } from './useGalleryData'
import { searchDirectory } from '../platform'
vi.mock('../platform', () => ({ searchDirectory: vi.fn() }))
vi.mock('../api', () => ({ api: {} }))

it('streams matches without a directory read, ignores superseded batches and cancels in place', async () => {
  let query = 'A'
  let recursive = true
  const search = vi.mocked(searchDirectory)
  search.mockImplementation((_path,_q,_rec,_batch,signal) =>
    new Promise(resolve => signal.addEventListener('abort', () => resolve(0))))
  const data = useGalleryData(() => 'D:\\',() => null,() => query,() => 'name',() => 'asc',() => false,() => recursive)
  const first = data.loadAll()
  await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(1))
  query = 'B'
  recursive = false
  const second = data.loadAll()
  await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(2))
  const [a,b] = search.mock.calls
  expect(a[2]).toBe(true)
  expect(a[4].aborted).toBe(true)
  expect(b[2]).toBe(false)
  const item = (name:string) => ({ path:'D:\\'+name,name,itemType:'file',tags:[] }) as unknown as Item
  a[3]([item('obsolete')])
  b[3]([item('first')])
  expect(data.searching.value).toBe(true)
  expect(data.filteredFileItems.value.map(f=>f.name)).toEqual(['first'])
  data.cancelSearch()
  b[3]([item('cancelled')])
  await Promise.all([first,second])
  expect(data.searching.value).toBe(false)
  expect(data.filteredFileItems.value.map(f=>f.name)).toEqual(['first'])
})
