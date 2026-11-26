;; Print inline objects org-element finds in each file, in document order.
;; Usage: emacs -Q --batch -l objects.el OUT ORG-LISP-DIR FILE...
;; Output lines: "FILE\t<path>" then "<type>\t<raw text, whitespace collapsed>".
(let* ((args command-line-args-left)
       (out (pop args))
       (lisp (pop args))
       (types '(bold italic underline strike-through code verbatim link
                timestamp latex-fragment footnote-reference statistics-cookie
                entity))
       (skip '(keyword dynamic-block drawer verse-block node-property))
       (elements '(headline planning property-drawer drawer item table src-block
                   example-block quote-block center-block special-block verse-block
                   export-block comment-block latex-environment fixed-width
                   horizontal-rule footnote-definition clock comment dynamic-block
                   diary-sexp))
       (elem-lines nil))
  (setq command-line-args-left nil)
  (unless (string-empty-p lisp) (add-to-list 'load-path lisp))
  (require 'org)
  (with-temp-file out
    (dolist (file args)
      (insert "FILE\t" file "\n")
      (let ((lines
             (with-temp-buffer
               (insert-file-contents file)
               (org-mode)
               (org-element-map (org-element-parse-buffer) types
                 (lambda (o)
                   (unless (org-element-lineage o skip)
                     (let* ((end (- (org-element-property :end o)
                                    (or (org-element-property :post-blank o) 0)))
                            (raw (buffer-substring-no-properties
                                  (org-element-property :begin o) end)))
                       (format "%s\t%s\n" (org-element-type o)
                               (string-trim (replace-regexp-in-string
                                             "[ \t\n]+" " " raw))))))))))
        (apply #'insert lines))
      (with-temp-buffer
        (insert-file-contents file)
        (org-mode)
        (let ((tree (org-element-parse-buffer)) (found '()))
          (org-element-map tree elements
            (lambda (e)
              (unless (org-element-lineage e '(dynamic-block drawer))
                (push (format "ELEM\t%s\n" (org-element-type e)) found))))
          (setq elem-lines (nreverse found))))
      (apply #'insert elem-lines))))
