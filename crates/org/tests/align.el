;; Align every *.src table in DIR with org-table-align, writing *.emacs.
;; Usage: emacs -Q --batch -l align.el DIR [ORG-LISP-DIR]
(let ((dir (nth 0 command-line-args-left))
      (lisp (nth 1 command-line-args-left)))
  (when (and lisp (not (string-empty-p lisp)))
    (add-to-list 'load-path lisp))
  (require 'org)
  (setq org-hide-emphasis-markers t)
  (dolist (f (directory-files dir t "\\.src\\'"))
    (with-temp-buffer
      (insert-file-contents f)
      (org-mode)
      (goto-char (point-min))
      (re-search-forward "|")
      (org-table-align)
      (write-region (point-min) (point-max)
                    (concat (file-name-sans-extension f) ".emacs") nil 'quiet)))
  (setq command-line-args-left nil))
