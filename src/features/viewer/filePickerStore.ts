import { create } from "zustand";

export const usePicker = create<{ target: string | null; set: (t: string | null) => void }>((set) => ({ target: null, set: (target) => set({ target }) }));

export function openFilePicker(target: string) {
  usePicker.getState().set(target);
}
