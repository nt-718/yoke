import { expect, it } from "vitest";
import { openFilePicker, usePicker } from "./filePickerStore";

it("閉じたあとに別の作業フォルダを選べる", () => {
  openFilePicker("project:one");
  expect(usePicker.getState().target).toBe("project:one");
  usePicker.getState().set(null);
  expect(usePicker.getState().target).toBeNull();
  openFilePicker("run:two");
  expect(usePicker.getState().target).toBe("run:two");
  usePicker.getState().set(null);
});
