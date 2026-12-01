;; Write word_start.txt: for a sample of characters C, whether Org reads a plain link,
;; an inline source block and an inline Babel call right after C in "a Chttp://x",
;; "a Csrc_sh{*b*}" and "a Ccall_f(x)".
;; Usage: emacs -Q --batch -l word_start.el ORG-LISP-DIR ORG-VERSION OUT
;; The sample: every character below U+0370 but line ends, every character of the
;; blocks where Emacs's script or combining classes change, and every 97th character
;; above, all among those Emacs's Unicode tables assign.
(let* ((args command-line-args-left)
       (lisp (pop args))
       (pin (pop args))
       (out (pop args))
       (coding-system-for-write 'utf-8-unix)
       (dense '((#x0 . #x36F) (#x480 . #x48F) (#x900 . #x97F) (#xF00 . #xFFF)
                (#x1AB0 . #x1AFF) (#x1D00 . #x1EFF) (#x20D0 . #x20FF)
                (#x2C60 . #x2C7F) (#xA670 . #xA67F) (#xA700 . #xA7FF)
                (#xAB30 . #xAB6F) (#xFB00 . #xFB06) (#xFE20 . #xFE2F)))
       (chars nil))
  (setq command-line-args-left nil)
  (add-to-list 'load-path lisp)
  (require 'org)
  (unless (equal (org-version) pin)
    (error "Org %s loaded from %s; the generator pins Org %s" (org-version) lisp pin))
  (require 'org-element)
  (setq org-element-use-cache nil)
  (dolist (r dense)
    (dotimes (k (1+ (- (cdr r) (car r))))
      (push (+ (car r) k) chars)))
  (let ((c #x370))
    (while (<= c #x10FFFF)
      (push c chars)
      (setq c (+ c 97))))
  (setq chars (sort (delete-dups chars) #'<))
  (defun word-start-found (c tail type)
    "Whether Org reads an object of TYPE right after C in \"a C\" TAIL."
    (with-temp-buffer
      (insert "a " (string c) tail "\n")
      (org-mode)
      (let ((at (+ 3 (length (string c)))))
        (and (org-element-map (org-element-parse-buffer) type
               (lambda (o) (= (org-element-property :begin o) at))
               nil t)
             t))))
  (with-temp-file out
    (insert (format ";; Written by word_start.el with Emacs %s and Org %s.\n"
                    emacs-version (org-version)))
    (insert ";; Code point, then 1 or 0: a plain link, an inline source block, an inline call.\n")
    (dolist (c chars)
      (unless (or (memq c '(?\n ?\r))
                  (and (>= c #xD800) (<= c #xDFFF))
                  (memq (get-char-code-property c 'general-category) '(Cn Co Cs)))
        (insert (format "%04X %d %d %d\n" c
                        (if (word-start-found c "http://x" 'link) 1 0)
                        (if (word-start-found c "src_sh{*b*}" 'inline-src-block) 1 0)
                        (if (word-start-found c "call_f(x)" 'inline-babel-call) 1 0)))))))
