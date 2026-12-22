import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { readStorage, writeStorage } from "../domain";
import { PDF_MARK_COLORS, withAlpha } from "../domain/pdfAnnotations";

const MARK_COLOR_KEY = "dailypaper.pdfMarkColor";

function loadMarkColor(): string {
  const stored = readStorage(MARK_COLOR_KEY);
  if (stored && PDF_MARK_COLORS.some((item) => item.value === stored)) return stored;
  return PDF_MARK_COLORS[0].value;
}

export function usePdfMarkColor() {
  const markColor = ref<string>(loadMarkColor());
  const activeMarkColor = computed(
    () => PDF_MARK_COLORS.find((item) => item.value === markColor.value) ?? PDF_MARK_COLORS[0],
  );
  const overlayStyle = computed<Record<string, string>>(() => ({
    "--epdf-text-selection": withAlpha(markColor.value, 0.32),
  }));
  const colorPaletteOpen = ref(false);
  const colorPaletteBelow = ref(false);
  const colorPickerRef = ref<HTMLElement | null>(null);
  const colorTriggerRef = ref<HTMLButtonElement | null>(null);

  function selectMarkColor(color: string): void {
    if (!PDF_MARK_COLORS.some((item) => item.value === color)) return;
    markColor.value = color;
    writeStorage(MARK_COLOR_KEY, color);
  }

  function positionColorPalette(): void {
    const rect = colorTriggerRef.value?.getBoundingClientRect();
    colorPaletteBelow.value = Boolean(rect && rect.top < 64);
  }

  function openColorPalette(): void {
    positionColorPalette();
    colorPaletteOpen.value = true;
  }

  function closeColorPalette(restoreFocus = false): void {
    if (!colorPaletteOpen.value) return;
    colorPaletteOpen.value = false;
    if (restoreFocus) void nextTick(() => colorTriggerRef.value?.focus());
  }

  function onColorTriggerClick(event: MouseEvent): void {
    if (event.detail === 0) {
      if (colorPaletteOpen.value) colorPaletteOpen.value = false;
      else openColorPalette();
      return;
    }
    if (window.matchMedia("(hover: hover)").matches) {
      openColorPalette();
    } else if (colorPaletteOpen.value) {
      colorPaletteOpen.value = false;
    } else {
      openColorPalette();
    }
  }

  function onColorPickerPointerEnter(event: PointerEvent): void {
    if (event.pointerType === "mouse") openColorPalette();
  }

  function onColorPickerPointerLeave(event: PointerEvent): void {
    if (event.pointerType === "mouse") colorPaletteOpen.value = false;
  }

  function onColorPickerFocusOut(event: FocusEvent): void {
    const next = event.relatedTarget;
    if (next instanceof Node && colorPickerRef.value?.contains(next)) return;
    colorPaletteOpen.value = false;
  }

  function onColorPickerKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape" || !colorPaletteOpen.value) return;
    event.preventDefault();
    event.stopPropagation();
    closeColorPalette(true);
  }

  function chooseMarkColor(color: string): void {
    selectMarkColor(color);
    closeColorPalette(true);
  }

  function onDocumentPointerDown(event: PointerEvent): void {
    if (!colorPaletteOpen.value) return;
    const target = event.target;
    if (target instanceof Node && colorPickerRef.value?.contains(target)) return;
    colorPaletteOpen.value = false;
  }

  onMounted(() => {
    document.addEventListener("pointerdown", onDocumentPointerDown, true);
  });
  onBeforeUnmount(() => {
    document.removeEventListener("pointerdown", onDocumentPointerDown, true);
  });

  return {
    markColor,
    activeMarkColor,
    overlayStyle,
    colorPaletteOpen,
    colorPaletteBelow,
    colorPickerRef,
    colorTriggerRef,
    closeColorPalette,
    onColorTriggerClick,
    onColorPickerPointerEnter,
    onColorPickerPointerLeave,
    onColorPickerFocusOut,
    onColorPickerKeydown,
    chooseMarkColor,
  };
}
