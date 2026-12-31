import { ref, reactive } from 'vue';

export type ToastType = 'success' | 'error' | 'info';

interface Toast {
  id: number;
  message: string;
  type: ToastType;
}

interface Labels {
  confirmLabel: string;
  cancelLabel: string;
}

interface ConfirmState {
  skipLabel?: string;
  visible: boolean;
  message: string;
  resolve: ((v: boolean | null) => void) | null;
  confirmLabel?: string;
  cancelLabel?: string;
}

let _id = 0;
const toasts = ref<Toast[]>([]);
const confirmState = reactive<ConfirmState>({ visible: false, message: '', resolve: null });

export function useToast() {
  const show = (message: string, type: ToastType = 'info', duration = 3000) => {
    const id = ++_id;
    toasts.value.push({ id, message, type });
    setTimeout(() => { toasts.value = toasts.value.filter(t => t.id !== id); }, duration);
  };

  function confirm(message: string, labels: Labels & { skipLabel: string }): Promise<boolean | null>;
  function confirm(message: string, labels?: Labels): Promise<boolean>;
  function confirm(message: string, labels?: Labels & { skipLabel?: string }): Promise<boolean | null> {
    return new Promise(resolve => {
      confirmState.resolve?.(confirmState.skipLabel ? null : false);
      confirmState.visible = true;
      confirmState.message = message;
      confirmState.confirmLabel = labels?.confirmLabel;
      confirmState.cancelLabel = labels?.cancelLabel;
      confirmState.skipLabel = labels?.skipLabel;
      confirmState.resolve = resolve;
    });
  }

  const resolveConfirm = (value: boolean | null) => {
    confirmState.visible = false;
    confirmState.resolve?.(value);
    confirmState.resolve = null;
  };

  return { toasts, confirmState, show, confirm, resolveConfirm };
}
