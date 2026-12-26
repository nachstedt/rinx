;;; rinx-eglot.el --- rinx's language server for reStructuredText and MyST, through Eglot  -*- lexical-binding: t; -*-

;; Eglot is built into Emacs 29 and later.
(require 'eglot)
(defun rinx-eglot-ensure ()
  "Start rinx for reStructuredText, and for Markdown in a Sphinx project.
Elsewhere, Markdown keeps the server `eglot-server-programs' names for it."
  (when (or (derived-mode-p 'rst-mode)
            (locate-dominating-file default-directory "conf.py"))
    ;; One entry, so that one server reads the project's pages in both formats.
    (setq-local eglot-server-programs
                (cons '((rst-mode
                         (markdown-mode :language-id "markdown")
                         (markdown-ts-mode :language-id "markdown"))
                        . ("rinx" "lsp"))
                      eglot-server-programs))
    (eglot-ensure)))
(dolist (hook '(rst-mode-hook markdown-mode-hook markdown-ts-mode-hook))
  (add-hook hook #'rinx-eglot-ensure))

;; Emacs 31.1 shows Flymake's diagnostics only for files listed in
;; `trusted-content', Eglot's included; later releases exempt Eglot, whose
;; diagnostics come from the server rather than from running the file.
(put 'eglot-flymake-backend 'flymake-always-safe t)
