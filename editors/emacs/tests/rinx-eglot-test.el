;;; rinx-eglot-test.el --- `rinx lsp' through Eglot  -*- lexical-binding: t; -*-

;; Drives `rinx lsp' through Eglot, configured by the rinx-eglot.el
;; docs/editors.rst shows, over a copy of editors/test-fixtures/workspace.
;;
;; Run by editors/run-tests.sh, which loads rinx-eglot.el first and names the
;; copy in RINX_TEST_WORKSPACE.

;;; Code:

(require 'cl-lib)
(require 'ert)
(require 'eglot)
(require 'flymake)

(defconst rinx-test-timeout 20
  "Seconds any one answer may take before a test fails rather than hangs.")

(defun rinx-test--wait (what predicate)
  "Return PREDICATE's first non-nil value, failing after `rinx-test-timeout'.
WHAT names what is waited for in the failure."
  (let ((deadline (+ (float-time) rinx-test-timeout))
        value)
    (while (and (not (setq value (funcall predicate)))
                (< (float-time) deadline))
      (accept-process-output nil 0.1))
    (or value (ert-fail (format "timed out waiting for %s" what)))))

;; The usual markdown-mode is a package, which this session has not: one of the
;; same name stands in, as only its name and its hook matter here.
(unless (fboundp 'markdown-mode)
  (define-derived-mode markdown-mode text-mode "Markdown")
  (add-to-list 'auto-mode-alist '("\\.md\\'" . markdown-mode)))

(defun rinx-test--index ()
  "The fixture's index.rst, visited, with Eglot connected to rinx."
  (rinx-test--page "index.rst"))

(defun rinx-test--page (file)
  "The fixture's FILE, visited, with Eglot connected to rinx."
  (let ((buffer (find-file-noselect
                 (expand-file-name file (getenv "RINX_TEST_WORKSPACE")))))
    (with-current-buffer buffer
      ;; `eglot-ensure' connects after the next command, and a batch session
      ;; runs none: run the hook it waits on.
      (run-hooks 'post-command-hook)
      (rinx-test--wait "Eglot to connect" #'eglot-current-server))
    buffer))

(defun rinx-test--at (line character)
  "The position of CHARACTER on LINE of the current buffer, as the protocol has it."
  `(:textDocument (:uri ,(concat "file://" (expand-file-name buffer-file-name)))
    :position (:line ,line :character ,character)))

(defun rinx-test--unanswered-p (result)
  "Whether RESULT is empty, or a completion list that is empty so far.
While the workspace scan runs, a completion of what it has yet to find is
a list without items, marked incomplete for the client to ask again."
  (or (seq-empty-p result)
      (and (plistp result)
           (eq (plist-get result :isIncomplete) t)
           (seq-empty-p (plist-get result :items)))))

(defun rinx-test--request (method params)
  "The server's answer to METHOD with PARAMS, asked again until it is not empty.
The workspace scan may still be running when it is first asked."
  (rinx-test--wait
   (format "an answer to %s" method)
   (lambda ()
     (let ((result (jsonrpc-request (eglot-current-server) method params)))
       (and (not (rinx-test--unanswered-p result)) result)))))

(defmacro rinx-test--with-index (&rest body)
  "Run BODY in the fixture's index.rst, printing Eglot's events if it fails."
  (declare (indent 0))
  `(with-current-buffer (rinx-test--index)
     (condition-case err
         (progn ,@body)
       ((debug error ert-test-failed)
        (message "--- Eglot events\n%s"
                 (with-current-buffer (jsonrpc-events-buffer (eglot-current-server))
                   (buffer-string)))
        (signal (car err) (cdr err))))))

(defun rinx-test--unknown-directive-p (diagnostic)
  "Whether Flymake's DIAGNOSTIC is the server's `directive.unknown'."
  (let ((lsp (alist-get 'eglot-lsp-diag (flymake-diagnostic-data diagnostic))))
    (equal (plist-get lsp :code) "directive.unknown")))

(ert-deftest rinx-eglot-underlines-the-unknown-directive ()
  (rinx-test--with-index
    ;; Flymake starts its backends on an idle timer, which a batch session
    ;; never fires: start them while waiting.
    ;; The fixture's unfinished last line also warns `interpreted.unclosed`,
    ;; so the unknown directive's diagnostic is picked by its code.
    (let* ((diagnostics (rinx-test--wait "diagnostics"
                                         (lambda () (flymake-start) (flymake-diagnostics))))
           (unknown (seq-filter #'rinx-test--unknown-directive-p diagnostics))
           (diagnostic (car unknown)))
      (should (= (length unknown) 1))
      (should (= (line-number-at-pos (flymake-diagnostic-beg diagnostic)) 10)))))

(ert-deftest rinx-eglot-hovers-the-title-a-reference-leads-to ()
  (rinx-test--with-index
    (let ((hover (rinx-test--request :textDocument/hover (rinx-test--at 7 4))))
      (should (string-search "**Installing**"
                             (plist-get (plist-get hover :contents) :value))))))

(ert-deftest rinx-eglot-opens-the-label-a-reference-leads-to ()
  (rinx-test--with-index
    (let* ((definition (rinx-test--request :textDocument/definition (rinx-test--at 7 4)))
           (location (if (vectorp definition) (aref definition 0) definition))
           (range (or (plist-get location :targetSelectionRange)
                      (plist-get location :range))))
      (should (string-suffix-p "/target.rst"
                               (or (plist-get location :targetUri)
                                   (plist-get location :uri))))
      ;; The label, `.. _install:`, not the start of the file.
      (should (equal (plist-get (plist-get range :end) :character) 12)))))

(ert-deftest rinx-eglot-lists-the-uses-of-the-label-a-reference-leads-to ()
  (rinx-test--with-index
    (let* ((references (rinx-test--request
                        :textDocument/references
                        (append (rinx-test--at 7 4) '(:context (:includeDeclaration t)))))
           (referenced (mapcar (lambda (reference)
                                 (format "%s:%d"
                                         (file-name-nondirectory (plist-get reference :uri))
                                         (plist-get (plist-get (plist-get reference :range) :start)
                                                    :line)))
                               references)))
      ;; The use in index.rst, and the label, `.. _install:`, in target.rst.
      (should (equal referenced '("index.rst:7" "target.rst:0"))))))

;; Each edit as FILE:LINE:CHARACTER=TEXT, from a rename's changes or its
;; document changes, whichever the client announced; nothing is applied.
(defun rinx-test--rename-edits (edit)
  (let (edits)
    (cl-loop for (uri text-edits) on (plist-get edit :changes) by #'cddr
             do (seq-doseq (text-edit text-edits)
                  (push (rinx-test--edit-string (substring (symbol-name uri) 1) text-edit) edits)))
    (seq-doseq (change (plist-get edit :documentChanges))
      (seq-doseq (text-edit (plist-get change :edits))
        (push (rinx-test--edit-string
               (plist-get (plist-get change :textDocument) :uri) text-edit)
              edits)))
    (sort edits #'string<)))

(defun rinx-test--edit-string (uri text-edit)
  (let ((start (plist-get (plist-get text-edit :range) :start)))
    (format "%s:%d:%d=%s" (file-name-nondirectory uri)
            (plist-get start :line) (plist-get start :character)
            (plist-get text-edit :newText))))

(ert-deftest rinx-eglot-renames-the-label-a-reference-leads-to ()
  (rinx-test--with-index
    (let ((edit (rinx-test--request
                 :textDocument/rename
                 (append (rinx-test--at 7 4) '(:newName "setup")))))
      ;; The use in index.rst, and the label's name in target.rst.
      (should (equal (rinx-test--rename-edits edit)
                     '("index.rst:7:10=setup" "target.rst:0:4=setup"))))))

(ert-deftest rinx-eglot-offers-a-noqa-for-the-unknown-directive ()
  (rinx-test--with-index
    (let* ((at '(:line 9 :character 0))
           (actions (rinx-test--request
                     :textDocument/codeAction
                     `(:textDocument ,(plist-get (rinx-test--at 9 0) :textDocument)
                       :range (:start ,at :end ,at)
                       :context (:diagnostics []))))
           (fix (aref actions 0)))
      (should (equal (plist-get fix :title) "Suppress directive.unknown with .. noqa:"))
      ;; Written on the directive's line, which it moves down.
      (should (equal (rinx-test--rename-edits (plist-get fix :edit))
                     '("index.rst:9:0=.. noqa: directive.unknown\n\n"))))))

(ert-deftest rinx-eglot-completes-the-label ()
  (rinx-test--with-index
    (let* ((completion (rinx-test--request :textDocument/completion (rinx-test--at 7 10)))
           (items (if (vectorp completion) completion (plist-get completion :items))))
      (should (seq-some (lambda (item) (equal (plist-get item :label) "install"))
                        items)))))

(ert-deftest rinx-eglot-completes-the-directive-name ()
  (rinx-test--with-index
    (let* ((completion (rinx-test--request :textDocument/completion (rinx-test--at 9 4)))
           (items (if (vectorp completion) completion (plist-get completion :items))))
      (should (seq-some (lambda (item) (equal (plist-get item :label) "figure"))
                        items)))))

(ert-deftest rinx-eglot-completes-the-role-name ()
  (rinx-test--with-index
    (let* ((completion (rinx-test--request :textDocument/completion (rinx-test--at 7 5)))
           (items (if (vectorp completion) completion (plist-get completion :items))))
      (should (seq-some (lambda (item) (equal (plist-get item :label) "ref"))
                        items)))))

(ert-deftest rinx-eglot-completes-the-domain-role-target ()
  (rinx-test--with-index
    (let* ((completion (rinx-test--request :textDocument/completion (rinx-test--at 13 14)))
           (items (if (vectorp completion) completion (plist-get completion :items))))
      (should (seq-some (lambda (item) (equal (plist-get item :label) "run"))
                        items)))))

;; The outline lists the title, and under it the function the file defines:
;; nested when the client takes it so, else naming the title as its holder.
(ert-deftest rinx-eglot-outlines-the-document ()
  (rinx-test--with-index
    (let* ((outline (rinx-test--request
                     :textDocument/documentSymbol
                     `(:textDocument (:uri ,(concat "file://" (expand-file-name buffer-file-name))))))
           (title (aref outline 0)))
      (should (equal (plist-get title :name) "Editor fixture"))
      (should (or (seq-some (lambda (symbol) (equal (plist-get symbol :name) "run"))
                            (plist-get title :children))
                  (seq-some (lambda (symbol)
                              (and (equal (plist-get symbol :name) "run")
                                   (equal (plist-get symbol :containerName) "Editor fixture")))
                            outline))))))

;; A workspace search finds the label of a document no buffer holds.
(ert-deftest rinx-eglot-searches-the-workspace ()
  (rinx-test--with-index
    (let ((found (rinx-test--request :workspace/symbol '(:query "instal"))))
      (should (seq-some (lambda (symbol)
                          (and (equal (plist-get symbol :name) "install")
                               (string-suffix-p "/target.rst"
                                                (plist-get (plist-get symbol :location) :uri))))
                        found)))))

;; The toctree folds, and its name is the first name coloured, as a directive.
(ert-deftest rinx-eglot-folds-and-colours-the-document ()
  (rinx-test--with-index
    (let* ((document `(:textDocument (:uri ,(concat "file://" (expand-file-name buffer-file-name)))))
           (folds (rinx-test--request :textDocument/foldingRange document))
           (tokens (rinx-test--request :textDocument/semanticTokens/full document)))
      (should (seq-some (lambda (range)
                          (and (equal (plist-get range :startLine) 3)
                               (equal (plist-get range :endLine) 5)))
                        folds))
      (should (equal (seq-take (plist-get tokens :data) 5) [3 3 9 0 0])))))

;; A Markdown page of the project is served by the server of the others.
(ert-deftest rinx-eglot-reads-markdown-in-a-sphinx-project ()
  (let ((server (with-current-buffer (rinx-test--index) (eglot-current-server))))
    (with-current-buffer (rinx-test--page "guide.md")
      (should (eq (eglot-current-server) server))
      (let* ((diagnostics (rinx-test--wait "diagnostics"
                                           (lambda () (flymake-start) (flymake-diagnostics))))
             (unknown (car (seq-filter #'rinx-test--unknown-directive-p diagnostics)))
             (completion (rinx-test--request :textDocument/completion (rinx-test--at 7 10)))
             (items (if (vectorp completion) completion (plist-get completion :items))))
        (should (= (line-number-at-pos (flymake-diagnostic-beg unknown)) 10))
        (should (seq-some (lambda (item) (equal (plist-get item :label) "install"))
                          items))))))

(ert-deftest rinx-eglot-leaves-a-readme-outside-a-sphinx-project ()
  (with-current-buffer
      (find-file-noselect (expand-file-name "../README.md" (getenv "RINX_TEST_WORKSPACE")))
    (run-hooks 'post-command-hook)
    (should (derived-mode-p 'markdown-mode))
    (should-not (local-variable-p 'eglot-server-programs))
    (should-not (eglot-current-server))))

;;; rinx-eglot-test.el ends here
