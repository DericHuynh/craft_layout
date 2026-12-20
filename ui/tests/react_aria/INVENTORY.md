# React Aria test inventory

Source: github.com/adobe/react-spectrum at commit 1f14b1aa861b0450fb4b8cba40021249d18d1e0f
(2026-12-17). Since the 2026 restructure the hook tests live in
`packages/react-aria/test/<package>/` and the state tests in
`packages/react-stately/test/<package>/`; the old `@react-aria/*/test`
directories are gone. Components are tested in
`packages/react-aria-components/test/` (here `rac/`).

Cases were extracted with the TypeScript parser: every `it(` / `test(`
(with `.skip`, `.only`, `.skipIf(..)`) under its `describe` path. An
`it.each` / `describe.each` table counts once (its name keeps the `%s`
placeholder), so the real number of runs is higher.

Totals: **3353 cases** in 227 files: react-aria hooks 1215, react-aria-components 1675, react-stately 463. `.each` tables: 83.

Ledger (`<package>.ledger`) groups files by the React Aria package they
exercise: hook tests by directory; component tests by the hook package
behind them (ListBox -> listbox, Modal/Popover -> overlays, Wizard ->
steplist, ShadowDOMFocus -> focus); state tests as `stately_<package>`.

Out of scope (not in any ledger): `@internationalized/*` (date math 359,
NumberParser 66, MessageDictionary 4, LocalizedStringDictionary 5): calendar
arithmetic and number parsing, with no accessibility surface of their own;
craft_ui's i18n is tracked elsewhere.

| ledger | tests | a11y relevance |
|---|---:|---|
| actiongroup | 6 | high: toolbar/radio-like roving focus, aria-pressed/checked, selection |
| aria-modal-polyfill | 5 | high: content outside a modal hidden from AT (aria-hidden) |
| autocomplete | 64 | high: virtual focus (aria-activedescendant) from a field into a list/menu, announcements |
| breadcrumbs | 15 | medium: navigation landmark, aria-current, link semantics |
| button | 34 | high: role, press via keyboard/virtual click, aria-pressed, disabled |
| calendar | 88 | high: grid of days, arrow/Page keys, labels, selection, RTL |
| checkbox | 65 | high: checked/mixed, group labelling, validation, keyboard |
| collections | 5 | low: collection building (node identity); feeds sets/levels |
| color | 88 | medium: slider/area/wheel value text, arrow/Page keys, labels |
| combobox | 59 | high: combobox pattern, activedescendant, open keys, announcements, aria-hidden outside |
| datepicker | 82 | high: segmented spinbuttons, keyboard entry, labels, dialog |
| dialog | 82 | high: dialog role/name, focus on open, modal focus containment, restore, dismiss |
| disclosure | 31 | high: aria-expanded/controls, keyboard toggle, hidden panel |
| dnd | 161 | high: keyboard and screen-reader drag and drop, drop target navigation, announcements |
| focus | 78 | high: FocusScope containment/restore/autofocus, focus manager |
| form | 15 | medium: validation exposure (aria-invalid, errormessage), focus first invalid |
| grid | 7 | high: grid keyboard navigation, focus mode (row/cell) |
| gridlist | 98 | high: grid/row roles, keyboard navigation, selection, actions, typeahead |
| group | 10 | medium: group role and disabled/invalid states |
| i18n | 11 | low: locale/direction detection; direction drives RTL keys |
| interactions | 289 | high: press/hover/long-press/focus/focus-visible/keyboard/move semantics |
| label | 11 | high: label/description association (aria-labelledby/describedby) |
| landmark | 42 | high: landmark navigation (F6), focus restore per landmark |
| link | 19 | medium: link role, press, disabled, href |
| listbox | 95 | high: listbox/option roles, selection, typeahead, keyboard, sections |
| live-announcer | 2 | high: polite/assertive announcements |
| menu | 95 | high: menu/menuitem roles, submenus, keyboard, typeahead, selection, focus restore |
| meter | 5 | medium: meter role, value text |
| numberfield | 31 | high: spinbutton semantics, step keys, announcements |
| overlays | 109 | high: dismiss (escape/outside), aria-hidden outside, positioning (n/a), scroll lock |
| progress | 30 | medium: progressbar role, value/indeterminate |
| radio | 40 | high: radiogroup, roving tab stop, arrows (RTL), required/invalid |
| searchfield | 20 | medium: searchbox, Escape clears, Enter submits |
| select | 50 | high: button+listbox pattern, typeahead on trigger, hidden native select |
| selection | 7 | high: selection manager, keyboard selection, typeahead, focus |
| separator | 11 | low: separator role/orientation |
| slider | 60 | high: slider role, value text, arrows/Page/Home/End, RTL, multi-thumb |
| spinbutton | 14 | high: spinbutton keys and value text, announcements |
| ssr | 9 | n/a: server rendering id generation |
| stately_calendar | 7 | low: calendar state (focused date math) |
| stately_checkbox | 17 | medium: group state, validation |
| stately_color | 38 | n/a: color math |
| stately_combobox | 20 | medium: open/close/focus state of combobox |
| stately_data | 142 | n/a: list/tree data helpers |
| stately_disclosure | 15 | medium: expanded state |
| stately_numberfield | 3 | low: number stepping state |
| stately_searchfield | 7 | low: search state |
| stately_selection | 3 | high: selection manager semantics (replace/toggle, disabled) |
| stately_slider | 7 | medium: slider value state, steps |
| stately_table | 11 | low: column width math |
| stately_toast | 10 | medium: toast queue, visible toasts, priority |
| stately_tokenfield | 97 | low: token text model |
| stately_tooltip | 8 | medium: tooltip warmup/cooldown state |
| stately_tree | 1 | medium: expanded keys |
| stately_utils | 20 | n/a: controlled state helper |
| stately_virtualizer | 57 | low: virtual layout math (feeds set size/position) |
| steplist | 35 | medium: step list semantics, aria-current |
| switch | 24 | high: switch role, checked, keyboard |
| table | 170 | high: grid/table roles, row/col indices, sort, selection, column resizing keyboard |
| tabs | 44 | high: tablist/tab/tabpanel, roving focus, manual/auto activation, RTL |
| tag | 42 | high: tag group (grid), removal keys, focus after removal, announcements |
| textfield | 25 | medium: textbox labelling, invalid/required, description |
| toast | 18 | high: toast region landmark, alert role, focus management, F6 |
| toggle | 25 | high: aria-pressed, toggle groups, roving focus |
| tokenfield | 102 | medium: token editing field, keyboard between tokens |
| toolbar | 14 | high: toolbar role, arrow-key roving, orientation, RTL |
| tooltip | 22 | high: tooltip role, describedby, shows on keyboard focus, Escape |
| tree | 120 | high: tree/treeitem, expand/collapse keys, levels, selection, typeahead |
| utils | 304 | low: DOM helpers; a few (isFocusable, scrollIntoView, keyboard) feed a11y behaviors |
| visually-hidden | 2 | low: hiding visually but not from AT |

## Files

| file | ledger | tests | of which .each |
|---|---|---:|---:|
| actiongroup/useActionGroup.test.ts | actiongroup | 6 | 0 |
| aria-modal-polyfill/index.test.tsx | aria-modal-polyfill | 5 | 0 |
| autocomplete/useSearchAutocomplete.test.js | autocomplete | 2 | 0 |
| breadcrumbs/useBreadcrumbItem.test.js | breadcrumbs | 4 | 0 |
| breadcrumbs/useBreadcrumbs.test.js | breadcrumbs | 2 | 0 |
| button/useButton.test.js | button | 7 | 0 |
| calendar/useCalendar.test.js | calendar | 17 | 2 |
| checkbox/useCheckboxGroup.test.tsx | checkbox | 12 | 0 |
| collections/CollectionBuilder.test.js | collections | 5 | 0 |
| color/useColorField.test.js | color | 7 | 0 |
| color/useColorWheel.test.tsx | color | 12 | 0 |
| combobox/useComboBox.test.js | combobox | 6 | 0 |
| datepicker/useDatePicker.test.tsx | datepicker | 1 | 0 |
| dialog/useDialog.test.js | dialog | 12 | 0 |
| disclosure/useDisclosure.test.ts | disclosure | 9 | 0 |
| dnd/DropTargetKeyboardNavigation.test.tsx | dnd | 7 | 0 |
| dnd/dnd.ssr.test.js | dnd | 1 | 0 |
| dnd/dnd.test.js | dnd | 80 | 0 |
| dnd/useClipboard.test.js | dnd | 16 | 0 |
| dnd/useDraggableCollection.test.js | dnd | 13 | 0 |
| dnd/useDroppableCollection.test.js | dnd | 18 | 0 |
| focus/FocusScope.test.js | focus | 67 | 4 |
| focus/FocusScopeOwnerDocument.test.js | focus | 8 | 0 |
| grid/useGrid.test.js | grid | 7 | 0 |
| i18n/languagechange.test.js | i18n | 3 | 0 |
| i18n/server.test.js | i18n | 1 | 0 |
| i18n/useListFormatter.test.js | i18n | 2 | 0 |
| i18n/useLocale.test.js | i18n | 3 | 0 |
| i18n/useNumberFormatter.test.js | i18n | 2 | 0 |
| interactions/Focusable.test.js | interactions | 14 | 0 |
| interactions/PressResponder.test.js | interactions | 5 | 0 |
| interactions/Pressable.test.js | interactions | 13 | 0 |
| interactions/createKeyboardShortcutHandler.test.js | interactions | 15 | 0 |
| interactions/focusSafely.test.js | interactions | 4 | 0 |
| interactions/useContextMenu.test.tsx | interactions | 10 | 0 |
| interactions/useFocus.test.js | interactions | 10 | 0 |
| interactions/useFocusVisible.test.js | interactions | 20 | 0 |
| interactions/useFocusWithin.test.js | interactions | 7 | 0 |
| interactions/useHover.test.js | interactions | 22 | 0 |
| interactions/useInteractOutside.shadow.test.js | interactions | 6 | 0 |
| interactions/useInteractOutside.test.js | interactions | 24 | 0 |
| interactions/useKeyboard.test.js | interactions | 24 | 0 |
| interactions/useLongPress.test.js | interactions | 10 | 0 |
| interactions/useMove.test.js | interactions | 16 | 0 |
| interactions/usePress.test.js | interactions | 89 | 0 |
| label/useField.test.js | label | 4 | 0 |
| label/useLabel.test.js | label | 7 | 0 |
| landmark/useLandmark.ssr.test.js | landmark | 1 | 0 |
| landmark/useLandmark.test.tsx | landmark | 41 | 0 |
| link/useLink.test.js | link | 3 | 0 |
| live-announcer/LiveAnnouncer.test.ts | live-announcer | 2 | 1 |
| menu/useMenu.test.tsx | menu | 5 | 0 |
| menu/useMenuTrigger.test.js | menu | 5 | 0 |
| numberfield/useNumberField.test.ts | numberfield | 3 | 0 |
| overlays/DismissButton.test.tsx | overlays | 4 | 0 |
| overlays/Overlay.test.js | overlays | 1 | 0 |
| overlays/ariaHideOutside.test.js | overlays | 24 | 0 |
| overlays/calculatePosition.test.ts | overlays | 2 | 0 |
| overlays/useModal.ssr.test.js | overlays | 1 | 0 |
| overlays/useModal.test.js | overlays | 4 | 0 |
| overlays/useModalOverlay.test.js | overlays | 2 | 0 |
| overlays/useOverlay.shadow.test.js | overlays | 2 | 0 |
| overlays/useOverlay.test.js | overlays | 8 | 0 |
| overlays/useOverlayPosition.browser.test.tsx | overlays | 2 | 2 |
| overlays/useOverlayPosition.test.tsx | overlays | 14 | 0 |
| overlays/useOverlayTrigger.test.js | overlays | 3 | 0 |
| overlays/usePopover.shadow.test.tsx | overlays | 2 | 0 |
| overlays/usePopover.test.tsx | overlays | 1 | 0 |
| overlays/usePreventScroll.test.js | overlays | 4 | 0 |
| progress/useProgressBar.test.js | progress | 6 | 0 |
| searchfield/useSearchField.test.js | searchfield | 12 | 0 |
| select/HiddenSelect.test.tsx | select | 9 | 1 |
| selection/useSelectableCollection.test.js | selection | 7 | 0 |
| slider/useSlider.test.js | slider | 13 | 0 |
| slider/useSliderThumb.test.js | slider | 14 | 0 |
| spinbutton/useSpinButton.test.js | spinbutton | 14 | 0 |
| ssr/SSRProvider.ssr.test.js | ssr | 3 | 0 |
| ssr/SSRProvider.test.js | ssr | 6 | 0 |
| table/tableResizingTests.tsx | table | 30 | 0 |
| table/useTable.test.tsx | table | 2 | 0 |
| table/useTableBackwardCompat.test.tsx | table | 1 | 0 |
| tag/useTagGroup.test.js | tag | 4 | 0 |
| textfield/useTextField.test.js | textfield | 9 | 0 |
| toast/useToast.test.js | toast | 4 | 0 |
| tooltip/useTooltip.test.js | tooltip | 6 | 0 |
| utils/DOMFunctions.test.tsx | utils | 7 | 0 |
| utils/animation.test.tsx | utils | 2 | 0 |
| utils/domHelpers.test.js | utils | 21 | 2 |
| utils/filterDOMProps.test.ts | utils | 5 | 0 |
| utils/getMetaValue.test.js | utils | 5 | 0 |
| utils/getNonce.test.js | utils | 13 | 0 |
| utils/getScrollOffset.browser.test.tsx | utils | 39 | 0 |
| utils/getScrollParents.browser.test.tsx | utils | 70 | 0 |
| utils/isFocusable.test.tsx | utils | 4 | 0 |
| utils/isScrollable.browser.test.tsx | utils | 56 | 0 |
| utils/keyboard.test.ts | utils | 20 | 0 |
| utils/mergeProps.rsc.test.js | utils | 1 | 0 |
| utils/mergeProps.test.jsx | utils | 10 | 0 |
| utils/mergeRefs.test.tsx | utils | 2 | 0 |
| utils/runAfterKeyboard.test.ts | utils | 13 | 0 |
| utils/runAfterTransition.test.ts | utils | 7 | 0 |
| utils/scrollIntoView.test.ts | utils | 2 | 0 |
| utils/shadowTreeWalker.test.tsx | utils | 6 | 0 |
| utils/useEvent.test.tsx | utils | 4 | 0 |
| utils/useFormReset.test.tsx | utils | 6 | 0 |
| utils/useId.test.jsx | utils | 2 | 0 |
| utils/useObjectRef.test.js | utils | 7 | 0 |
| utils/useViewportSize.ssr.test.tsx | utils | 2 | 0 |
| visually-hidden/VisuallyHidden.test.tsx | visually-hidden | 2 | 0 |
| rac/AriaAutocomplete.test-util.tsx | autocomplete | 36 | 0 |
| rac/AriaMenu.test-util.tsx | menu | 27 | 0 |
| rac/AriaTree.test-util.tsx | tree | 4 | 0 |
| rac/Autocomplete.test.tsx | autocomplete | 26 | 0 |
| rac/Breadcrumbs.ssr.test.js | breadcrumbs | 1 | 0 |
| rac/Breadcrumbs.test.js | breadcrumbs | 8 | 0 |
| rac/Button.browser.test.tsx | button | 3 | 1 |
| rac/Button.test.js | button | 24 | 0 |
| rac/Calendar.test.js | calendar | 37 | 2 |
| rac/Checkbox.sr-focus.browser.test.tsx | checkbox | 6 | 0 |
| rac/Checkbox.test.js | checkbox | 27 | 1 |
| rac/CheckboxGroup.test.js | checkbox | 20 | 2 |
| rac/ColorArea.test.js | color | 12 | 0 |
| rac/ColorField.test.js | color | 15 | 0 |
| rac/ColorPicker.test.js | color | 1 | 0 |
| rac/ColorSlider.test.js | color | 12 | 0 |
| rac/ColorSwatch.test.js | color | 9 | 0 |
| rac/ColorSwatchPicker.test.js | color | 8 | 1 |
| rac/ColorWheel.test.js | color | 12 | 0 |
| rac/ComboBox.browser.test.tsx | combobox | 2 | 0 |
| rac/ComboBox.ssr.test.js | combobox | 2 | 0 |
| rac/ComboBox.test.js | combobox | 49 | 4 |
| rac/DateField.test.js | datepicker | 29 | 1 |
| rac/DatePicker.test.js | datepicker | 17 | 0 |
| rac/DateRangePicker.test.js | datepicker | 17 | 0 |
| rac/Dialog.browser.test.tsx | dialog | 2 | 2 |
| rac/Dialog.ssr.test.js | dialog | 1 | 0 |
| rac/Dialog.test.js | dialog | 30 | 4 |
| rac/Disclosure.ssr.test.js | disclosure | 1 | 0 |
| rac/Disclosure.test.js | disclosure | 21 | 0 |
| rac/DropZone.test.js | dnd | 20 | 0 |
| rac/FieldError.test.js | form | 5 | 0 |
| rac/FileTrigger.test.js | dnd | 6 | 0 |
| rac/Form.browser.test.tsx | form | 1 | 0 |
| rac/Form.test.js | form | 9 | 0 |
| rac/GridList.browser.test.tsx | gridlist | 3 | 0 |
| rac/GridList.shadow.test.tsx | gridlist | 4 | 0 |
| rac/GridList.ssr.test.js | gridlist | 1 | 0 |
| rac/GridList.test.js | gridlist | 90 | 14 |
| rac/Group.test.tsx | group | 10 | 0 |
| rac/HiddenDateInput.test.js | datepicker | 3 | 0 |
| rac/Link.test.js | link | 16 | 0 |
| rac/ListBox.ssr.test.js | listbox | 2 | 0 |
| rac/ListBox.test.js | listbox | 93 | 4 |
| rac/Menu.test.tsx | menu | 57 | 1 |
| rac/Meter.test.js | meter | 5 | 0 |
| rac/Modal.browser.test.tsx | overlays | 1 | 0 |
| rac/NavigationTree.test.tsx | tree | 23 | 0 |
| rac/NumberField.test.js | numberfield | 28 | 3 |
| rac/Popover.test.js | overlays | 15 | 1 |
| rac/PreviewTrigger.test.js | overlays | 19 | 0 |
| rac/ProgressBar.test.js | progress | 7 | 0 |
| rac/ProgressList.test.js | progress | 17 | 2 |
| rac/RadioGroup.test.js | radio | 40 | 0 |
| rac/RangeCalendar.shadow.test.tsx | calendar | 9 | 0 |
| rac/RangeCalendar.test.tsx | calendar | 25 | 2 |
| rac/SearchField.test.js | searchfield | 8 | 0 |
| rac/Select.ssr.test.js | select | 1 | 0 |
| rac/Select.test.js | select | 40 | 1 |
| rac/Separator.test.js | separator | 11 | 2 |
| rac/ShadowDOMFocus.browser.test.tsx | focus | 3 | 0 |
| rac/Sheet.test.js | dialog | 37 | 0 |
| rac/Slider.ssr.test.js | slider | 1 | 0 |
| rac/Slider.test.js | slider | 32 | 1 |
| rac/Switch.test.js | switch | 24 | 0 |
| rac/Table.browser.test.tsx | table | 2 | 0 |
| rac/Table.ssr.test.js | table | 1 | 0 |
| rac/Table.test.js | table | 126 | 3 |
| rac/Tabs.browser.test.tsx | tabs | 1 | 0 |
| rac/Tabs.ssr.test.js | tabs | 1 | 0 |
| rac/Tabs.test.js | tabs | 42 | 0 |
| rac/TagGroup.ssr.test.js | tag | 1 | 0 |
| rac/TagGroup.test.js | tag | 37 | 1 |
| rac/TextField.browser.test.tsx | textfield | 1 | 0 |
| rac/TextField.test.js | textfield | 15 | 0 |
| rac/TimeField.test.js | datepicker | 15 | 1 |
| rac/Toast.test.js | toast | 14 | 0 |
| rac/Toggle.browser.test.tsx | toggle | 1 | 1 |
| rac/ToggleButton.test.js | toggle | 11 | 0 |
| rac/ToggleButtonGroup.test.js | toggle | 13 | 0 |
| rac/TokenField.browser.test.tsx | tokenfield | 94 | 1 |
| rac/TokenField.scroll.browser.test.tsx | tokenfield | 4 | 2 |
| rac/TokenField.test.js | tokenfield | 4 | 0 |
| rac/Toolbar.test.tsx | toolbar | 14 | 1 |
| rac/Tooltip.browser.test.tsx | tooltip | 1 | 0 |
| rac/Tooltip.test.js | tooltip | 15 | 0 |
| rac/Tree.browser.test.tsx | tree | 1 | 0 |
| rac/Tree.ssr.test.js | tree | 1 | 0 |
| rac/Tree.test.tsx | tree | 91 | 5 |
| rac/Treeble.test.js | table | 8 | 0 |
| rac/VirtualizedMenu.test.tsx | menu | 1 | 0 |
| rac/Wizard.test.js | steplist | 35 | 6 |
| stately/calendar/useCalendarState.test.ts | stately_calendar | 7 | 1 |
| stately/checkbox/useCheckboxGroupState.test.tsx | stately_checkbox | 17 | 0 |
| stately/color/Color.test.tsx | stately_color | 29 | 0 |
| stately/color/useColor.test.js | stately_color | 3 | 0 |
| stately/color/useColorFieldState.test.js | stately_color | 6 | 0 |
| stately/combobox/useComboBoxState.test.js | stately_combobox | 20 | 0 |
| stately/data/useAsyncList.test.js | stately_data | 31 | 0 |
| stately/data/useListData.test.js | stately_data | 49 | 0 |
| stately/data/useTreeData.test.js | stately_data | 62 | 0 |
| stately/disclosure/useDisclosureGroupState.test.ts | stately_disclosure | 9 | 0 |
| stately/disclosure/useDisclosureState.test.ts | stately_disclosure | 6 | 0 |
| stately/numberfield/useNumberFieldState.test.ts | stately_numberfield | 3 | 0 |
| stately/searchfield/useSearchFieldState.test.js | stately_searchfield | 7 | 0 |
| stately/selection/SelectionManager.test.js | stately_selection | 3 | 0 |
| stately/slider/useSliderState.test.js | stately_slider | 7 | 0 |
| stately/table/TableUtils.test.js | stately_table | 11 | 0 |
| stately/toast/useToastState.test.js | stately_toast | 10 | 0 |
| stately/tokenfield/TokenFieldValue.test.ts | stately_tokenfield | 97 | 0 |
| stately/tooltip/useTooltipTriggerState.test.js | stately_tooltip | 8 | 0 |
| stately/tree/useTreeState.test.js | stately_tree | 1 | 0 |
| stately/utils/number.test.ts | stately_utils | 6 | 0 |
| stately/utils/useControlledState.test.tsx | stately_utils | 14 | 0 |
| stately/virtualizer/GridLayout.test.ts | stately_virtualizer | 6 | 0 |
| stately/virtualizer/LayoutInfo.test.tsx | stately_virtualizer | 1 | 0 |
| stately/virtualizer/ListLayout.test.ts | stately_virtualizer | 6 | 0 |
| stately/virtualizer/ScrollAnchor.test.ts | stately_virtualizer | 44 | 0 |
