;; Align each table with org-table-align and print the result.
;; Usage: emacs -Q --batch -l align.el IN OUT ORG-LISP-DIR ORG-VERSION, tables separated by NUL bytes.
(let* ((args command-line-args-left)
       (in (pop args))
       (out (pop args))
       (lisp (pop args))
       (pin (pop args))
       (coding-system-for-read 'utf-8-unix)
       (coding-system-for-write 'utf-8-unix))
  (setq command-line-args-left nil)
  (add-to-list 'load-path lisp)
  (require 'org)
  (unless (equal (org-version) pin)
    (error "Org %s loaded from %s; the tests pin Org %s" (org-version) lisp pin))
  (setq org-hide-emphasis-markers t)
  (let ((tables (with-temp-buffer
                  (insert-file-contents in)
                  (split-string (buffer-string) "\0"))))
    (with-temp-file out
      (insert (org-version))
      (dolist (table tables)
        (insert "\0")
        (insert
         (with-temp-buffer
           (insert table)
           (org-mode)
           (goto-char (point-min))
           (re-search-forward "|")
           (org-table-align)
           (buffer-string)))))))
