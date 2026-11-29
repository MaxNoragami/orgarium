;; Print the link org-link-make-string writes for each target and label.
;; Usage: emacs -Q --batch -l link.el IN OUT ORG-LISP-DIR ORG-VERSION, each input a target, a newline and a label, separated by NUL bytes.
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
  (let ((links (with-temp-buffer
                 (insert-file-contents in)
                 (split-string (buffer-string) "\0"))))
    (with-temp-file out
      (insert (org-version))
      (dolist (link links)
        (let ((parts (split-string link "\n")))
          (insert "\0")
          (insert (org-link-make-string (car parts) (cadr parts))))))))
