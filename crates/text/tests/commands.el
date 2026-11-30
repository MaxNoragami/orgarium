;; -*- lexical-binding: t -*-
;; Print what Org does when it runs commands one after another at a point.
;; Usage: emacs -Q --batch -l commands.el IN OUT ORG-LISP-DIR ORG-VERSION, each input the command names separated by spaces, a newline, the point as a byte offset, a newline and the text, separated by NUL bytes.
;; Each output is, for each command in turn, its status, ok or error, a newline, and the text after it, separated by record separators (byte 30).
;; Each command is the one interactive command after the one before, as `last-command' tells it.
;; The clock reads 2026-11-27 10:05, and marking a task done adds CLOSED:.
(let* ((args command-line-args-left)
       (in (pop args))
       (out (pop args))
       (lisp (pop args))
       (pin (pop args))
       (coding-system-for-read 'utf-8-unix)
       (coding-system-for-write 'utf-8-unix)
       (commands `(("todo-right" . ,(lambda () (org-todo 'right)))
                   ("todo-left" . ,(lambda () (org-todo 'left)))
                   ("priority-up" . ,(lambda () (org-priority 'up)))
                   ("priority-down" . ,(lambda () (org-priority 'down)))
                   ("checkbox" . org-toggle-checkbox)
                   ("demote" . org-do-demote)
                   ("promote" . org-do-promote)
                   ("demote-subtree" . org-demote-subtree)
                   ("promote-subtree" . org-promote-subtree))))
  (setq command-line-args-left nil)
  (add-to-list 'load-path lisp)
  (require 'org)
  (require 'cl-lib)
  (unless (equal (org-version) pin)
    (error "Org %s loaded from %s; the tests pin Org %s" (org-version) lisp pin))
  (setq org-log-done 'time)
  (let ((docs (with-temp-buffer
                (insert-file-contents in)
                (split-string (buffer-string) "\0")))
        (now (encode-time (list 0 5 10 27 11 2026 nil nil nil))))
    (with-temp-file out
      (insert (org-version))
      (dolist (doc docs)
        (let* ((parts (split-string doc "\n"))
               (names (split-string (nth 0 parts) " "))
               (at (string-to-number (nth 1 parts)))
               (text (mapconcat #'identity (nthcdr 2 parts) "\n"))
               (statuses nil))
          (insert "\0"
                  (with-temp-buffer
                    (insert text)
                    (org-mode)
                    (goto-char (byte-to-position (1+ at)))
                    (setq last-command nil)
                    (cl-letf (((symbol-function 'current-time) (lambda () now)))
                      (dolist (name names)
                        (let ((command (cdr (assoc name commands))))
                          (unless command
                            (error "No command %s" name))
                          (setq this-command (intern name))
                          (push (concat (condition-case nil
                                            (progn (funcall command) "ok")
                                          (error "error"))
                                        "\n"
                                        (buffer-substring-no-properties (point-min) (point-max)))
                                statuses)
                          (setq last-command this-command))))
                    (mapconcat #'identity (nreverse statuses) "\x1e"))))))))
