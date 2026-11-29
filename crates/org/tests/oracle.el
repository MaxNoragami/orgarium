;; Print Org's version, then headlines, objects and plain text with U+200B that org-element finds.
;; Usage: emacs -Q --batch -l oracle.el OUT ORG-LISP-DIR FILE...
(let* ((args command-line-args-left)
       (out (pop args))
       (lisp (pop args))
       (types '(bold italic underline strike-through code verbatim link
                timestamp latex-fragment footnote-reference statistics-cookie
                entity)))
  (setq command-line-args-left nil)
  (unless (string-empty-p lisp) (add-to-list 'load-path lisp))
  (require 'org)
  (defun oracle-show (s)
    (replace-regexp-in-string "\u200b" "<ZWSP>" (string-trim s)))
  (with-temp-file out
    (insert "ORG\t" (org-version) "\n")
    (dolist (file args)
      (insert "FILE\t" file "\n")
      (let ((lines
             (with-temp-buffer
               (let ((coding-system-for-read 'utf-8-unix))
                 (insert-file-contents file))
               (org-mode)
               (org-element-map (org-element-parse-buffer)
                   (append '(headline plain-text) types)
                 (lambda (o)
                   (cond
                    ((stringp o)
                     (when (and (string-search "\u200b" o)
                                (org-element-lineage o '(paragraph)))
                       (format "TEXT\t%s\n" (oracle-show o))))
                    ((eq (org-element-type o) 'headline)
                     (let ((p (org-element-property :priority o)))
                       (format "HEADLINE\t%s\t%s\t%s\t%s\n"
                               (or (org-element-property :todo-keyword o) "-")
                               (if p (char-to-string p) "-")
                               (org-element-property :raw-value o)
                               (mapconcat #'identity
                                          (org-element-property :tags o) ":"))))
                    (t
                     (let ((end (- (org-element-property :end o)
                                   (or (org-element-property :post-blank o) 0))))
                       (format "%s\t%s\n" (org-element-type o)
                               (oracle-show (buffer-substring-no-properties
                                             (org-element-property :begin o)
                                             end)))))))))))
        (apply #'insert lines)))))
