import { onBeforeUnmount, ref } from 'vue';

export function useGalleryPreviewResize() {
  const previewWidth = ref(300);
  const isResizing = ref(false);

  const handleMouseMove = (e: MouseEvent) => {
    if (!isResizing.value) return;
    const newWidth = window.innerWidth - e.clientX;
    if (newWidth >= 200 && newWidth <= 600) previewWidth.value = newWidth;
  };

  const stopResizing = () => {
    isResizing.value = false;
    document.removeEventListener('mousemove', handleMouseMove);
    document.removeEventListener('mouseup', stopResizing);
    document.body.style.cursor = '';
    document.body.style.userSelect = '';
  };

  onBeforeUnmount(stopResizing);

  const startResizing = () => {
    isResizing.value = true;
    document.addEventListener('mousemove', handleMouseMove);
    document.addEventListener('mouseup', stopResizing);
    document.body.style.cursor = 'col-resize';
    document.body.style.userSelect = 'none';
  };

  return {
    previewWidth,
    isResizing,
    startResizing,
    stopResizing,
  };
}
