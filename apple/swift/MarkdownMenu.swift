import UIKit

@MainActor
func markdownSelectionMenu(
  _ editor: UITextView, range: NSRange, suggested: [UIMenuElement],
  isCurrent: @escaping @MainActor () -> Bool
) -> UIMenu? {
  func permits(_ view: UITextView) -> Bool {
    // A discontiguous selection can have the same enclosing range.
    if #available(iOS 26.0, *), view.selectedRanges.count != 1 { return false }
    return view.isEditable && view.markedTextRange == nil && view.selectedRange == range
      && isCurrent()
  }
  guard range.length > 0, permits(editor), let source = editor.text else { return nil }
  let items = markdownFormats(source, range).map { title, command, checked in
    UIAction(title: title, state: checked ? .on : .off) { [weak editor] _ in
      // The field may have been recycled or changed since the menu was presented.
      guard let editor, editor.isFirstResponder, permits(editor),
        editor.text.utf8.elementsEqual(source.utf8),
        let edit = markdownEdit(editor.textStorage, range, command)
      else { return }
      editor.selectedRange = edit.span
      if edit.text.length == 0 {
        editor.deleteBackward()
      } else {
        editor.insertText(edit.text.string)
      }
      editor.selectedRange = edit.selection
    }
  }
  guard !items.isEmpty else { return nil }
  return UIMenu(children: suggested + [UIMenu(title: "Format", children: items)])
}

extension SessionView {
  func textView(
    _ textView: UITextView, editMenuForTextIn range: NSRange,
    suggestedActions: [UIMenuElement]
  ) -> UIMenu? {
    guard let area = textView as? SceneTextArea else { return nil }
    let id = UInt32(clamping: area.tag)
    guard let generation = snapshot?.node(id)?.generation else { return nil }
    return markdownSelectionMenu(area, range: range, suggested: suggestedActions) {
      [weak self, weak area] in
      guard let self, let area, self.views[id] === area,
        self.snapshot?.node(id)?.generation == generation,
        let hints: ExactSceneFieldHints = self.snapshot?.row(id, .fieldhints),
        hints.markdown != 0
      else { return false }
      return self.textInputPermitsEdit(area)
    }
  }

  @available(iOS 26.0, *)
  func textView(
    _ textView: UITextView, editMenuForTextInRanges ranges: [NSValue],
    suggestedActions: [UIMenuElement]
  ) -> UIMenu? {
    guard ranges.count == 1 else { return nil }
    return self.textView(
      textView, editMenuForTextIn: ranges[0].rangeValue, suggestedActions: suggestedActions)
  }
}
