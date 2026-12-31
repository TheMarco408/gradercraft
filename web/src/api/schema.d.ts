// Generated from contract/openapi.json. Run npm run generate:api to update.
export interface paths {
    "/auth/me": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Auth Status */
        get: operations["auth_status_auth_me_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/auth/logout": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Logout
         * @description Sign out. A signed-in account's sessions all end; for the owner, every owner cookie of this server run ends, in every browser. Clears the session cookie and the owner cookie.
         */
        post: operations["logout_auth_logout_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/auth/login": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Password Sign In
         * @description Sign in with a local account's email and password. Sets the session cookie. 401 when the email and password do not match an account, 429 (with Retry-After) after repeated failures, 404 when sign-in is off.
         */
        post: operations["password_sign_in_auth_login_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/auth/invite": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Accept Invite
         * @description Set a password with an invite link's token, and sign in. Sets the session cookie. 410 when the link is unknown, used or expired; 422 when the password or address is refused; 404 when sign-in is off.
         */
        post: operations["accept_invite_auth_invite_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/auth/owner": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Owner Link
         * @description The one-time link that makes this browser the owner: from this computer, a code that has not been used, is less than a minute old and was made since this server started sets the owner cookie for this server run (named gradercraft_owner_<port>, HttpOnly, SameSite=Strict, a session cookie with no Max-Age; the server refuses it after it stops or after the owner signs out). With any code, used, expired or wrong, the answer is the same 303 to /, without the cookie when the code was refused. The desktop app opens its window with such a link; gradercraft serve prints one.
         */
        get: operations["owner_link_auth_owner_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/invites": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Create Invite
         * @description Make a one-time invite link for an email address, valid for 7 days (admins only). The token is only in `path`, after `#`. 403 for anyone but an admin, 409 when sign-in is off, 422 for an address sign-in does not allow.
         */
        post: operations["create_invite_api_invites_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/staff": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Staff */
        get: operations["staff_api_staff_get"];
        put?: never;
        /** Add Staff */
        post: operations["add_staff_api_staff_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/staff/role": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Change Staff Role */
        put: operations["change_staff_role_api_staff_role_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/staff/remove": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Remove Staff */
        post: operations["remove_staff_api_staff_remove_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workspace": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get Workspace */
        get: operations["get_workspace_api_workspace_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Assignments */
        get: operations["assignments_api_assignments_get"];
        put?: never;
        /**
         * Create Assignment
         * @description Create an assignment. 403 `{"detail": "Only instructors can create assignments."}` for anyone but an instructor.
         */
        post: operations["create_assignment_api_assignments_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignment-summaries": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Assignment Summaries */
        get: operations["assignment_summaries_api_assignment_summaries_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/drafts/preview": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Preview
         * @description A step of writing an answer key. 403 `{"detail": "Only instructors can change the answer key."}` for anyone but an instructor.
         */
        post: operations["preview_api_drafts_preview_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/drafts/edit": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Edit Preview
         * @description A step of writing an answer key. 403 `{"detail": "Only instructors can change the answer key."}` for anyone but an instructor.
         */
        post: operations["edit_preview_api_drafts_edit_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/drafts/balance-points": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Balance Draft Points
         * @description New points that add up to the target. The editor applies
         *     them as edits, so they can be undone like any other change. 403 `{"detail": "Only instructors can change the answer key."}` for anyone but an instructor.
         */
        post: operations["balance_draft_points_api_drafts_balance_points_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/drafts/pdf": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Preview Pdf
         * @description A step of writing an answer key. 403 `{"detail": "Only instructors can change the answer key."}` for anyone but an instructor.
         */
        post: operations["preview_pdf_api_drafts_pdf_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/drafts/layout": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Preview Layout
         * @description Where the header and each question sit on the draft's PDF, to edit them in place. 403 `{"detail": "Only instructors can change the answer key."}` for anyone but an instructor.
         */
        post: operations["preview_layout_api_drafts_layout_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Update Assignment
         * @description Save the answer key. Once the assignment has scans or submissions,
         *     an instructor may still change anything that keeps the same questions;
         *     the grades follow (`store_answer_key`).
         */
        put: operations["update_assignment_api_assignments__assignment_id__put"];
        post?: never;
        /** Delete Assignment */
        delete: operations["delete_assignment_api_assignments__assignment_id__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/questions/{question_id}/rubric": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Save Rubric */
        put: operations["save_rubric_api_assignments__assignment_id__questions__question_id__rubric_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/answer-fields": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Answer Fields Of
         * @description Every question (or part) of the answer key that takes an answer.
         *
         *     A draft keeps a multiple-choice question's options as lines of its
         *     text; they are listed here as choices, which is what saving a correct
         *     one makes them.
         */
        get: operations["answer_fields_of_api_assignments__assignment_id__answer_fields_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/key-check": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Key Check
         * @description What `check_key` says about this assignment's answer key.
         */
        get: operations["key_check_api_assignments__assignment_id__key_check_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/source": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Source */
        get: operations["source_api_assignments__assignment_id__source_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/qa": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Qa */
        get: operations["qa_api_assignments__assignment_id__qa_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/pdf": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Pdf */
        get: operations["pdf_api_assignments__assignment_id__pdf_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/blank-pdf": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Blank Pdf
         * @description The PDF students write on, exactly as Download folder saves it: the version's template, or one made from the saved answer key.
         */
        get: operations["blank_pdf_api_assignments__assignment_id__blank_pdf_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Submissions */
        get: operations["submissions_api_assignments__assignment_id__submissions_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/statistics": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Statistics */
        get: operations["statistics_api_assignments__assignment_id__statistics_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/questions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Questions */
        get: operations["questions_api_assignments__assignment_id__submissions__submission_id__questions_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/answers": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Answers */
        get: operations["answers_api_assignments__assignment_id__submissions__submission_id__answers_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/document": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Document */
        get: operations["document_api_assignments__assignment_id__submissions__submission_id__document_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Answer */
        get: operations["answer_api_assignments__assignment_id__submissions__submission_id__answers__question_id__get"];
        /** Save */
        put: operations["save_api_assignments__assignment_id__submissions__submission_id__answers__question_id__put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/me": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Me
         * @description Who this caller is here: the owner.
         */
        get: operations["me_api_me_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/change-requests": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List Change Requests */
        get: operations["list_change_requests_api_assignments__assignment_id__change_requests_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/change-requests/{request_id}/{decision}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Decide Change Request */
        post: operations["decide_change_request_api_assignments__assignment_id__change_requests__request_id___decision__post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/student-suggestions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * List Student Suggestions
         * @description Those still waiting: all of them for an instructor, a grader's own for a grader.
         */
        get: operations["list_student_suggestions"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/student-suggestions/{suggestion_id}/{decision}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Decide Student Suggestion
         * @description Instructors only. approve gives the paper the suggested student, unless its student changed since (409); dismiss changes nothing else.
         */
        post: operations["decide_student_suggestion"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/student-suggestions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Suggest Student
         * @description Suggest another student for a paper that has one. The paper keeps its student until an instructor approves.
         */
        post: operations["suggest_student"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/agent-grades": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Save Agent Grades
         * @description An AI assistant's copy merged back.
         *
         *     The assistant is a grader account of its own here (`merge.actor`),
         *     under the same rule a grader who joined from another account has:
         *     it may grade an answer nobody has graded, or one it graded last; a
         *     grade anyone else gave becomes a change request the owner approves
         *     or dismisses (`Q`). Each grade goes through `save_grade`, so it is
         *     checked against the current rubric, scored and recorded like any
         *     other. Only the owner sends a copy home: it made the copy.
         */
        post: operations["save_agent_grades_api_assignments__assignment_id__agent_grades_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/answer-key": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Replace Assignment Key
         * @description Store a whole answer key while grading is under way (owner only).
         *
         *     Before any submission this is the Answers & rubric page's own save. After,
         *     it is `answer_key.replace_answer_key(strict=True)`: the questions must
         *     stay the same, a renamed or re-pointed rubric is carried into the
         *     grades and re-scored, and a key that would drop a rubric option a
         *     saved grade uses is refused whole (422). Used for fixes an AI
         *     assistant suggested and the teacher accepted; whether the
         *     assignment's qa.md file follows is the caller's business, because
         *     write-back never carries the key to files.
         */
        put: operations["replace_assignment_key_api_assignments__assignment_id__answer_key_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Assistant Overview
         * @description What the assignment is ready for, and the copies and key folders made so far.
         */
        get: operations["assistant_overview_api_assignments__assignment_id__assistant_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/leftovers": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Leftovers
         * @description Copies still on disk, and whether grading is done: once it is, the
         *     browser offers to delete them.
         */
        get: operations["leftovers_api_assignments__assignment_id__assistant_leftovers_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/copies": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Make Copy
         * @description A redacted copy for the assistant (every answer image is read for
         *     the student's name first, so this takes a moment).
         *     On a system where the assistant is not fenced, 422 unless
         *     `confirm_unfenced` is true.
         */
        post: operations["make_copy_api_assignments__assignment_id__assistant_copies_post"];
        /**
         * Delete All Copies
         * @description Delete every copy made from this assignment (the web page asks first:
         *     results not yet merged are lost). Never anything but those copies.
         */
        delete: operations["delete_all_copies_api_assignments__assignment_id__assistant_copies_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/copies/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Delete Copy */
        delete: operations["delete_copy_api_assignments__assignment_id__assistant_copies__name__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/copies/{name}/merge": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Preview Merge
         * @description What merging the copy back would do; nothing is written.
         */
        get: operations["preview_merge_api_assignments__assignment_id__assistant_copies__name__merge_get"];
        put?: never;
        /**
         * Merge Copy
         * @description Merge it back: the assistant's readings where the answer had none or only
         *     Tesseract's, AI grades where nobody graded, change requests elsewhere.
         *     A copy with nothing left in it is then deleted.
         */
        post: operations["merge_copy_api_assignments__assignment_id__assistant_copies__name__merge_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/copies/{name}/suggestions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Copy Suggestions */
        get: operations["copy_suggestions_api_assignments__assignment_id__assistant_copies__name__suggestions_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/copies/{name}/suggestions/{suggestion_id}/accept": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Accept Fix
         * @description Store the fix in the workspace's key, and in qa.md when `key_file` says so.
         */
        post: operations["accept_fix_api_assignments__assignment_id__assistant_copies__name__suggestions__suggestion_id__accept_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/copies/{name}/suggestions/{suggestion_id}/dismiss": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Dismiss Fix */
        post: operations["dismiss_fix_api_assignments__assignment_id__assistant_copies__name__suggestions__suggestion_id__dismiss_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/key-folders": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Make Key Folder
         * @description A folder beside the workspace with the assignment's key and no student work. The body may be empty. On a system where the assistant is not fenced, 422 unless confirm_unfenced is true.
         */
        post: operations["make_key_folder_api_assignments__assignment_id__assistant_key_folders_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/assistant/key-folders/use": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Use Key Folder
         * @description Store the key the assistant wrote, checked first.
         */
        post: operations["use_key_folder_api_assignments__assignment_id__assistant_key_folders_use_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assets/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Asset */
        get: operations["asset_api_assets__name__get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/jobs": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Job Status */
        get: operations["job_status_api_jobs_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/feedback": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Feedback */
        get: operations["feedback_api_assignments__assignment_id__submissions__submission_id__feedback_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/feedback": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Feedback Archive */
        get: operations["feedback_archive_api_assignments__assignment_id__feedback_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/jobs/{assignment_id}/{submission_id}/retry": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Retry */
        post: operations["retry_api_jobs__assignment_id___submission_id__retry_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/events": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Events */
        get: operations["events_api_events_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scan-setup": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get Scan Setup */
        get: operations["get_scan_setup_api_assignments__assignment_id__scan_setup_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Patch Scan Setup */
        patch: operations["patch_scan_setup_api_assignments__assignment_id__scan_setup_patch"];
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List Scans */
        get: operations["list_scans_api_assignments__assignment_id__scans_get"];
        put?: never;
        /** Upload Scan */
        post: operations["upload_scan_api_assignments__assignment_id__scans_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/analyze": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Analyze Scan */
        post: operations["analyze_scan_api_assignments__assignment_id__scans__batch_id__analyze_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/groups": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Review Scan */
        put: operations["review_scan_api_assignments__assignment_id__scans__batch_id__groups_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/process": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Process Scan */
        post: operations["process_scan_api_assignments__assignment_id__scans__batch_id__process_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/pdf": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Scan Pdf */
        get: operations["scan_pdf_api_assignments__assignment_id__scans__batch_id__pdf_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/remove": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Remove Scan */
        post: operations["remove_scan_api_assignments__assignment_id__scans__batch_id__remove_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Delete Scan */
        delete: operations["delete_scan_api_assignments__assignment_id__scans__batch_id__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/restore": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Restore Scan */
        post: operations["restore_scan_api_assignments__assignment_id__scans__batch_id__restore_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/pages/{page_number}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Scan Page */
        get: operations["scan_page_api_assignments__assignment_id__scans__batch_id__pages__page_number__get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/arrange": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Arrange Scan */
        post: operations["arrange_scan_api_assignments__assignment_id__scans__batch_id__arrange_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/scans/{batch_id}/arrange/undo": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Undo Arrangement */
        post: operations["undo_arrangement_api_assignments__assignment_id__scans__batch_id__arrange_undo_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/removal": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Removal */
        get: operations["removal_api_assignments__assignment_id__submissions__submission_id__removal_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/remove": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Remove */
        post: operations["remove_api_assignments__assignment_id__submissions__submission_id__remove_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/removed-submissions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Removed */
        get: operations["removed_api_assignments__assignment_id__removed_submissions_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/removed-submissions/{submission_id}/restore": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Restore
         * @description Undo a removal. Returns the (now empty) record's last state.
         */
        post: operations["restore_api_assignments__assignment_id__removed_submissions__submission_id__restore_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/from-template": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Create From Template
         * @description Create an assignment. 403 `{"detail": "Only instructors can create assignments."}` for anyone but an instructor.
         */
        post: operations["create_from_template_api_assignments_from_template_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/from-folder-key": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Create From Folder Key
         * @description Create an assignment from an answer key in a folder on the server's computer, keeping the pictures it names. Only for the person at that computer. 403 `{"detail": "Only instructors can create assignments."}` for anyone but an instructor.
         */
        post: operations["create_from_folder_key_api_assignments_from_folder_key_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/outline": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get Outline */
        get: operations["get_outline_api_assignments__assignment_id__outline_get"];
        /** Save Outline */
        put: operations["save_outline_api_assignments__assignment_id__outline_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/outline/recut": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Retry Recut */
        post: operations["retry_recut_api_assignments__assignment_id__outline_recut_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/outline/find-areas": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Find Areas */
        post: operations["find_areas_api_assignments__assignment_id__outline_find_areas_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/outline/area-check": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Decide Area Check */
        post: operations["decide_area_check_api_assignments__assignment_id__outline_area_check_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/template": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get Template */
        get: operations["get_template_api_assignments__assignment_id__template_get"];
        /** Replace Template */
        put: operations["replace_template_api_assignments__assignment_id__template_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/outline/overlay": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get Overlay */
        get: operations["get_overlay_api_assignments__assignment_id__outline_overlay_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/template/generate": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Generate Template
         * @description Make the template from the answer key.
         *
         *     `style` is an assignment style's ID, or empty for the standard look; left
         *     out, the assignment keeps the style it was last generated with.
         */
        post: operations["generate_template_api_assignments__assignment_id__template_generate_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/versions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Create Version */
        post: operations["create_version_api_assignments__assignment_id__versions_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/versions/{version}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Delete Version */
        delete: operations["delete_version_api_assignments__assignment_id__versions__version__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/duplicate": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Duplicate
         * @description Create an assignment. 403 `{"detail": "Only instructors can create assignments."}` for anyone but an instructor.
         */
        post: operations["duplicate_api_assignments__assignment_id__duplicate_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignment-styles": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List Styles */
        get: operations["list_styles_api_assignment_styles_get"];
        put?: never;
        /** Create Style */
        post: operations["create_style_api_assignment_styles_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignment-styles/pages": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Upload Page */
        post: operations["upload_page_api_assignment_styles_pages_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignment-styles/starter-header": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Starter Header
         * @description The header a built header starts from: replace its placeholder text.
         */
        get: operations["starter_header_api_assignment_styles_starter_header_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignment-styles/preview": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Preview Style
         * @description Draw a style that is not saved yet, on a sample or the given assignment.
         */
        post: operations["preview_style_api_assignment_styles_preview_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignment-styles/{style_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Update Style */
        put: operations["update_style_api_assignment_styles__style_id__put"];
        post?: never;
        /** Delete Style */
        delete: operations["delete_style_api_assignment_styles__style_id__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignment-styles/{style_id}/export": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Export Style */
        get: operations["export_style_api_assignment_styles__style_id__export_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignment-styles/import": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Import Style */
        post: operations["import_style_api_assignment_styles_import_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/course/checks": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get Checks */
        get: operations["get_checks_api_course_checks_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Patch Checks */
        patch: operations["patch_checks_api_course_checks_patch"];
        trace?: never;
    };
    "/api/course/points": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get Points */
        get: operations["get_points_api_course_points_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Patch Points */
        patch: operations["patch_points_api_course_points_patch"];
        trace?: never;
    };
    "/api/assignments/{assignment_id}/question-assignments": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Get Assignments */
        get: operations["get_assignments_api_assignments__assignment_id__question_assignments_get"];
        /** Put Assignments */
        put: operations["put_assignments_api_assignments__assignment_id__question_assignments_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/needs-look": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Needs Look
         * @description Everything a person should look at before handing back: the most serious first, then by student and question. Empty while there are no papers.
         */
        get: operations["needs_look_api_assignments__assignment_id__needs_look_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/hand-back-check": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Hand Back Check
         * @description Whether the assignment can be handed back: how many answers are graded and what stands in the way, blocking problems before warnings. It warns and never forbids.
         */
        get: operations["hand_back_check_api_assignments__assignment_id__hand_back_check_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/regrade-requests": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List Requests */
        get: operations["list_requests_api_assignments__assignment_id__regrade_requests_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}/regrade-requests": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Record */
        post: operations["record_api_assignments__assignment_id__submissions__submission_id__answers__question_id__regrade_requests_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/regrade-requests/{request_id}/resolve": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Resolve */
        post: operations["resolve_api_assignments__assignment_id__regrade_requests__request_id__resolve_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/regrade-requests/{request_id}/deny": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Deny */
        post: operations["deny_api_assignments__assignment_id__regrade_requests__request_id__deny_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/question-images": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Upload Image */
        post: operations["upload_image_api_question_images_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/answer-import/preview": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Preview Answer Import
         * @description What importing this file would change; nothing is saved.
         */
        post: operations["preview_answer_import_api_assignments__assignment_id__answer_import_preview_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/answer-import/handwritten/key-folder": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Handwritten Key Folder
         * @description An answer-key folder for the AI assistant: the blank assignment and
         *     the teacher's filled-in copy, never student work. The assistant's key
         *     comes back through `key-folders/{name}/preview`, not straight in.
         *     On a system where the assistant is not fenced, 422 unless
         *     `confirm_unfenced=true`.
         */
        post: operations["handwritten_key_folder_api_assignments__assignment_id__answer_import_handwritten_key_folder_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/answer-import/key-folders/{name}/preview": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Key Folder Preview
         * @description What the key the assistant wrote would change; nothing is saved.
         */
        post: operations["key_folder_preview_api_assignments__assignment_id__answer_import_key_folders__name__preview_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/roster": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List Students */
        get: operations["list_students_api_roster_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/roster/students": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Add Student */
        post: operations["add_student_api_roster_students_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/roster/students/{student_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Edit Student */
        put: operations["edit_student_api_roster_students__student_id__put"];
        post?: never;
        /** Remove Student */
        delete: operations["remove_student_api_roster_students__student_id__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/roster/import/preview": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Preview Import */
        post: operations["preview_import_api_roster_import_preview_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/roster/import": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Import Roster */
        post: operations["import_roster_api_roster_import_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/questions/{question_id}/rubric/draft/plan": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Rubric Plan */
        get: operations["rubric_plan_api_assignments__assignment_id__questions__question_id__rubric_draft_plan_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/questions/{question_id}/rubric/draft": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Make Rubric Draft */
        post: operations["make_rubric_draft_api_assignments__assignment_id__questions__question_id__rubric_draft_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/ai-drafts": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Draft Job */
        get: operations["draft_job_api_assignments__assignment_id__ai_drafts_get"];
        put?: never;
        /** Start Drafts */
        post: operations["start_drafts_api_assignments__assignment_id__ai_drafts_post"];
        /** Dismiss Drafts */
        delete: operations["dismiss_drafts_api_assignments__assignment_id__ai_drafts_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/ai-drafts/plan": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Draft Plan */
        get: operations["draft_plan_api_assignments__assignment_id__ai_drafts_plan_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/ai-drafts/cancel": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Cancel Drafts */
        post: operations["cancel_drafts_api_assignments__assignment_id__ai_drafts_cancel_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}/ai-review": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Confirm Draft */
        post: operations["confirm_draft_api_assignments__assignment_id__submissions__submission_id__answers__question_id__ai_review_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/read-answers": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Read Job */
        get: operations["read_job_api_assignments__assignment_id__read_answers_get"];
        put?: never;
        /** Start Reading */
        post: operations["start_reading_api_assignments__assignment_id__read_answers_post"];
        /** Dismiss Reading */
        delete: operations["dismiss_reading_api_assignments__assignment_id__read_answers_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/read-answers/plan": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Read Plan */
        get: operations["read_plan_api_assignments__assignment_id__read_answers_plan_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/read-answers/cancel": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Cancel Reading */
        post: operations["cancel_reading_api_assignments__assignment_id__read_answers_cancel_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/canvas/grades": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Canvas Grades */
        get: operations["canvas_grades_api_assignments__assignment_id__canvas_grades_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/canvas/gradebook/columns": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Canvas Gradebook Columns */
        post: operations["canvas_gradebook_columns_api_assignments__assignment_id__canvas_gradebook_columns_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/canvas/gradebook": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Canvas Gradebook */
        post: operations["canvas_gradebook_api_assignments__assignment_id__canvas_gradebook_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/canvas": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Canvas Status */
        get: operations["canvas_status_api_canvas_get"];
        /** Canvas Connect */
        put: operations["canvas_connect_api_canvas_put"];
        post?: never;
        /** Canvas Disconnect */
        delete: operations["canvas_disconnect_api_canvas_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/canvas/courses": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Canvas Courses */
        get: operations["canvas_courses_api_canvas_courses_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/canvas/courses/{course_id}/assignments": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Canvas Assignments */
        get: operations["canvas_assignments_api_canvas_courses__course_id__assignments_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/canvas/post": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Canvas Post Job */
        get: operations["canvas_post_job_api_assignments__assignment_id__canvas_post_get"];
        put?: never;
        /** Canvas Post */
        post: operations["canvas_post_api_assignments__assignment_id__canvas_post_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/canvas/post/cancel": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Canvas Post Cancel */
        post: operations["canvas_post_cancel_api_assignments__assignment_id__canvas_post_cancel_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/canvas/import": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Canvas Import Job */
        get: operations["canvas_import_job_api_assignments__assignment_id__canvas_import_get"];
        put?: never;
        /** Canvas Import */
        post: operations["canvas_import_api_assignments__assignment_id__canvas_import_post"];
        /** Canvas Import Dismiss */
        delete: operations["canvas_import_dismiss_api_assignments__assignment_id__canvas_import_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/health": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Setup Health */
        get: operations["setup_health_api_setup_health_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/ai": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Setup Ai */
        get: operations["setup_ai_api_setup_ai_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/ai/provider": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Choose Provider */
        put: operations["choose_provider_api_setup_ai_provider_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/ai/handwriting": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Choose Handwriting */
        put: operations["choose_handwriting_api_setup_ai_handwriting_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/ai/consent": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Withdraw Consent */
        delete: operations["withdraw_consent_api_setup_ai_consent_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/ai/services": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Add Service
         * @description Add a service from the list (if it is not there yet), save its key
         *     in the password store, and test it with a prompt with no student data.
         */
        post: operations["add_service_api_setup_ai_services_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/ai/providers/{name}/test": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Test Provider */
        post: operations["test_provider_api_setup_ai_providers__name__test_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/ai/providers/{name}/key": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Forget Key */
        delete: operations["forget_key_api_setup_ai_providers__name__key_delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/setup/ai/providers/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Remove Provider */
        delete: operations["remove_provider_api_setup_ai_providers__name__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/student": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Set Student
         * @description Say whose paper it is. A grader fills in a missing student or confirms the one there; another student is refused with 409.
         */
        put: operations["set_student_api_assignments__assignment_id__submissions__submission_id__student_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/late": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /**
         * Set Late
         * @description Mark a paper as turned in late, or take the mark off. Instructors only; no score changes.
         */
        put: operations["set_late_api_assignments__assignment_id__submissions__submission_id__late_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/places": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Paper Places */
        get: operations["paper_places_api_assignments__assignment_id__submissions__submission_id__places_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/boxes": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Paper Boxes */
        get: operations["paper_boxes_api_assignments__assignment_id__submissions__submission_id__boxes_get"];
        /** Save Paper Boxes */
        put: operations["save_paper_boxes_api_assignments__assignment_id__submissions__submission_id__boxes_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/{submission_id}/pdf": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Submission Pdf */
        get: operations["submission_pdf_api_assignments__assignment_id__submissions__submission_id__pdf_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/submissions/match": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Match Roster */
        post: operations["match_roster_api_assignments__assignment_id__submissions_match_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/server": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Info */
        get: operations["info_api_server_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/server/proof": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Key Proof
         * @description Proof that this server holds its server home's key, for the desktop app before it trusts a server it did not start: the HMAC-SHA256 of the nonce with the key, under a purpose of its own, as hex. Open to this computer without the owner cookie, like GET /api/server. 422 when the nonce is not 64 hexadecimal digits.
         */
        get: operations["key_proof_api_server_proof_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/server/quit": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Quit Server
         * @description Stop the server from its own page: the browser app's Quit button.
         */
        post: operations["quit_server_api_server_quit_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workspaces": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List Workspaces */
        get: operations["list_workspaces_api_workspaces_get"];
        put?: never;
        /** Create Workspace */
        post: operations["create_workspace_api_workspaces_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workspaces/{workspace_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Update Workspace */
        put: operations["update_workspace_api_workspaces__workspace_id__put"];
        post?: never;
        /** Remove Workspace */
        delete: operations["remove_workspace_api_workspaces__workspace_id__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workspaces/{workspace_id}/delete": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Delete Workspace */
        post: operations["delete_workspace_api_workspaces__workspace_id__delete_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/help/update": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Last Update Check
         * @description What the last check for updates found in the past day, or null. Asks the internet nothing. For the person at this computer only.
         */
        get: operations["last_update_check_api_help_update_get"];
        put?: never;
        /**
         * Check For Update
         * @description Ask GitHub now whether a newer GraderCraft is published. Sends nothing about the person or their courses. 503 when the check could not be made. For the person at this computer only.
         */
        post: operations["check_for_update_api_help_update_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/help/update/install": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Update Install State
         * @description Whether this GraderCraft can update itself, what would be interrupted, and how far an update is. Asks the internet nothing. For the person at this computer only.
         */
        get: operations["update_install_state_api_help_update_install_get"];
        put?: never;
        /**
         * Install Update
         * @description Download the newest version, check its signature, install it and open GraderCraft again. Answers at once; read the state for progress. 409 when this GraderCraft cannot update itself, an update already runs, or work would be interrupted. For the person at this computer only.
         */
        post: operations["install_update_api_help_update_install_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/help/health": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Computer Health
         * @description Whether this computer is ready to grade. Needs no course. For the person at this computer only.
         */
        get: operations["computer_health_api_help_health_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/help/courses-folder": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Courses Folder
         * @description What is in the folder new courses go in: the listed courses there and the space they use, and course folders that are not on the course list. For the person at this computer only.
         */
        get: operations["courses_folder_api_help_courses_folder_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/help/courses-folder/show": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Show Courses Folder
         * @description Open the folder new courses go in, in Finder, Explorer or the file manager. 409 when it is not there or could not be opened. For the person at this computer only.
         */
        post: operations["show_courses_folder_api_help_courses_folder_show_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/help/computer": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Computer */
        get: operations["computer_api_help_computer_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/help/courses/{workspace_id}/storage": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Storage */
        get: operations["storage_api_help_courses__workspace_id__storage_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/help/courses/{workspace_id}/show-folder": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Show Folder */
        post: operations["show_folder_api_help_courses__workspace_id__show_folder_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workspaces/{workspace_id}/copies": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Save Copy */
        post: operations["save_copy_api_workspaces__workspace_id__copies_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/course-copies/{job_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Copy Status */
        get: operations["copy_status_api_course_copies__job_id__get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/course-copies/{job_id}/file": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Copy File */
        get: operations["copy_file_api_course_copies__job_id__file_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/course-copies/uploads": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Upload Copy */
        post: operations["upload_copy_api_course_copies_uploads_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/course-copies/uploads/{upload_id}/open": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Open Copy */
        post: operations["open_copy_api_course_copies_uploads__upload_id__open_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workspaces/{workspace_id}/next-term": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Next Term */
        post: operations["next_term_api_workspaces__workspace_id__next_term_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workspaces/{workspace_id}/freed-space": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Freed Space */
        get: operations["freed_space_api_workspaces__workspace_id__freed_space_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/folder-intake/browse": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Browse */
        post: operations["browse_api_folder_intake_browse_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/folder-intake/scan": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Scan */
        post: operations["scan_api_folder_intake_scan_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/folder-intake/file": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Folder File */
        post: operations["folder_file_api_folder_intake_file_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/course-storage": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Course Storage */
        get: operations["course_storage_api_course_storage_get"];
        /** Set Course Storage */
        put: operations["set_course_storage_api_course_storage_put"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/course-storage/check": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Check Folder */
        post: operations["check_folder_api_course_storage_check_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/course-storage/suggest": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Suggest */
        post: operations["suggest_api_course_storage_suggest_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workspaces/{workspace_id}/move": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Move Course */
        post: operations["move_course_api_workspaces__workspace_id__move_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/formula-sheets": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Upload Formula Sheet */
        post: operations["upload_formula_sheet_api_formula_sheets_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/folder": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Save Assignment Folder
         * @description Write the assignment as a new folder on this computer: the answer key, its pictures and formula sheet, the blank assignment PDFs and a note. Instructors at the computer running GraderCraft only. Nothing is overwritten.
         */
        post: operations["save_assignment_folder_api_assignments__assignment_id__folder_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/folder.zip": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Download Assignment Zip
         * @description The same folder as one zip file, for a browser on another computer. Instructors only. The x-download-problems header is a percent-encoded JSON list of what could not be included.
         */
        get: operations["download_assignment_zip_api_assignments__assignment_id__folder_zip_get"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assignments/{assignment_id}/answer-import/folder/preview": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Preview Folder Answer Import
         * @description What importing the answer key of a folder on this computer would change; the assignment is not changed. When it has no questions yet, the key's pictures and formula sheet are copied into the course. Instructors at the computer running GraderCraft only.
         */
        post: operations["preview_folder_answer_import_api_assignments__assignment_id__answer_import_folder_preview_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assistant/new-assignments": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * New Assignment Folders
         * @description The folders in which the teacher's AI assistant copies a PDF into a new assignment, newest first. Owner only.
         */
        get: operations["new_assignment_folders_api_assistant_new_assignments_get"];
        put?: never;
        /**
         * Make New Assignment Folder
         * @description A folder beside the course with this blank assignment PDF, for the AI assistant to copy into an answer key. Owner only. 413 over 50 MB; 422 for a file that is not a readable PDF and, on a system where the assistant is not fenced, unless `confirm_unfenced=true`.
         */
        post: operations["make_new_assignment_folder_api_assistant_new_assignments_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assistant/new-assignments/{name}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /**
         * Delete New Assignment Folder
         * @description Delete the folder. Assignments created from it stay. Owner only.
         */
        delete: operations["delete_new_assignment_folder_api_assistant_new_assignments__name__delete"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/assistant/new-assignments/{name}/review": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Review New Assignment
         * @description The answer key the assistant wrote, for the Create assignment editor. Its pictures are copied into the course; no assignment is created. With errors `qa_markdown` is null and nothing is copied. Owner only. 422 while `qa.md` is missing.
         */
        post: operations["review_new_assignment_api_assistant_new_assignments__name__review_post"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        /** AIReview */
        AIReview: {
            /** Expected Revision */
            expected_revision: string;
            /** Expected Context Revision */
            expected_context_revision: string;
        };
        /** AISetup */
        AISetup: {
            /** Provider */
            provider: string;
            /** Label */
            label: string;
            /** Cloud */
            cloud: boolean;
            /** Host */
            host: string;
            /** Problems */
            problems: string[];
            consent: components["schemas"]["ConsentInfo"] | null;
            /** Consent Given */
            consent_given: boolean;
            /** Cloud Allowed */
            cloud_allowed: boolean;
            /** Statement */
            statement: string;
            /** Providers */
            providers: components["schemas"]["ProviderInfo"][];
            /** Services */
            services: components["schemas"]["ServiceChoice"][];
            /** Keystore Available */
            keystore_available: boolean;
            /** Keystore Name */
            keystore_name: string;
            /** Keystore Reason */
            keystore_reason: string;
            /** Can Configure */
            can_configure: boolean;
            /** Handwriting Ai */
            handwriting_ai: boolean;
            /** Handwriting Ai Kind */
            handwriting_ai_kind: string;
            /** Handwriting Ai Reason */
            handwriting_ai_reason: string;
            /** Local Model For Handwriting */
            local_model_for_handwriting: boolean;
        };
        /** AcceptFix */
        AcceptFix: {
            /** Key File */
            key_file?: ("update" | "leave") | null;
        };
        /** AddService */
        AddService: {
            /** Name */
            name: string;
            /**
             * Key
             * @default
             */
            key: string;
        };
        /**
         * AgentGrade
         * @description One answer an AI assistant graded in its copy, coming home.
         */
        AgentGrade: {
            /** Submission Id */
            submission_id: number;
            /** Question Id */
            question_id: string;
            /** Rubric Labels */
            rubric_labels: string[];
            /**
             * Score Mode
             * @default rubric
             * @enum {string}
             */
            score_mode: "rubric" | "manual";
            /** Points Awarded */
            points_awarded?: number | null;
            /**
             * Analysis
             * @default
             */
            analysis: string;
        };
        /** AgentGradeOutcome */
        AgentGradeOutcome: {
            /** Submission Id */
            submission_id: number;
            /** Question Id */
            question_id: string;
            /**
             * Outcome
             * @enum {string}
             */
            outcome: "saved" | "requested" | "changed" | "refused" | "missing";
            /**
             * Message
             * @default
             */
            message: string;
        };
        /**
         * AgentGrades
         * @description An assistant's copy merged back.
         *
         *     `actor` names the copy (`agent:<copy>`), which the service treats as a
         *     grader account of its own: it fills what nobody graded, and anything
         *     else becomes a change request for the teacher. `readings` are stored
         *     first, and only where the answer has no reading or only a Tesseract one:
         *     the service decides at the moment it writes.
         */
        AgentGrades: {
            /** Actor */
            actor: string;
            /** Grades */
            grades?: components["schemas"]["AgentGrade"][];
            /** Readings */
            readings?: components["schemas"]["AgentReading"][];
        };
        /** AgentGradesResult */
        AgentGradesResult: {
            /** Outcomes */
            outcomes: components["schemas"]["AgentGradeOutcome"][];
            /** Readings */
            readings?: components["schemas"]["AgentReadingOutcome"][];
        };
        /**
         * AgentReading
         * @description One answer's text an AI assistant typed in its copy, coming home.
         */
        AgentReading: {
            /** Submission Id */
            submission_id: number;
            /** Question Id */
            question_id: string;
            /** Text */
            text: string;
        };
        /**
         * AgentReadingOutcome
         * @description `saved`; `kept` (a person's or an AI's reading is there, left alone);
         *     `changed` (the answer changed meanwhile: merge again); `missing`.
         */
        AgentReadingOutcome: {
            /** Submission Id */
            submission_id: number;
            /** Question Id */
            question_id: string;
            /**
             * Outcome
             * @enum {string}
             */
            outcome: "saved" | "kept" | "changed" | "missing";
            /**
             * Message
             * @default
             */
            message: string;
        };
        /** AnalyzeScan */
        AnalyzeScan: {
            /** Expected Revision */
            expected_revision: number;
            /**
             * Mode
             * @default fixed
             * @enum {string}
             */
            mode: "fixed" | "printed" | "individual";
            /** Pages Per Submission */
            pages_per_submission?: number | null;
        };
        /** Answer */
        Answer: {
            /** Workspace Id */
            workspace_id: string;
            /** Context Revision */
            context_revision: string;
            /** Revision */
            revision: string;
            /** Submission Id */
            submission_id: number;
            /** Version */
            version: string | null;
            question: components["schemas"]["Question"];
            /** Response Text */
            response_text: string;
            /** Response Source */
            response_source?: string | null;
            /** Response Provider */
            response_provider?: string | null;
            /** Response Image Url */
            response_image_url: string | null;
            /** Response Image Width */
            response_image_width: number | null;
            /** Response Image Height */
            response_image_height: number | null;
            /**
             * Score Mode
             * @enum {string}
             */
            score_mode: "rubric" | "manual";
            /** Points Awarded */
            points_awarded: number | null;
            /** Rubric Labels */
            rubric_labels: string[];
            /** Analysis */
            analysis: string;
            /**
             * Page Changed
             * @default false
             */
            page_changed: boolean;
            /**
             * Key Changed
             * @default false
             */
            key_changed: boolean;
        };
        /** AnswerBoxModel */
        AnswerBoxModel: {
            /**
             * Label
             * @default standard
             * @enum {string}
             */
            label: "standard" | "problem" | "question";
            /**
             * Space
             * @default blank
             * @enum {string}
             */
            space: "blank" | "lined" | "grid";
            /**
             * Border
             * @default false
             */
            border: boolean;
        };
        /** AnswerChoice */
        AnswerChoice: {
            /** Label */
            label: string;
            /** Text */
            text: string;
        };
        /**
         * AnswerFieldInfo
         * @description One question (or part) of the answer key as a place to put an answer.
         */
        AnswerFieldInfo: {
            /** Question Id */
            question_id: string;
            /** Version */
            version?: string | null;
            /** Label */
            label: string;
            /** Prompt */
            prompt: string;
            /** Points */
            points: number;
            /** Choices */
            choices: components["schemas"]["AnswerChoice"][];
            /** Answers */
            answers: string[];
        };
        /**
         * AnswerKeyReplace
         * @description A whole answer key, stored over the one the editor started from.
         */
        AnswerKeyReplace: {
            /** Qa Markdown */
            qa_markdown: string;
            /** Expected Qa Markdown */
            expected_qa_markdown: string;
        };
        /** AnswerKeyReplaced */
        AnswerKeyReplaced: {
            /**
             * Refreshed
             * @default 0
             */
            refreshed: number;
            /**
             * Regraded
             * @default 0
             */
            regraded: number;
        };
        /**
         * AreaCheck
         * @description Where one assignment version's answer areas stand: found, then checked.
         */
        AreaCheck: {
            /**
             * Status
             * @enum {string}
             */
            status: "finding" | "failed" | "unchecked" | "checked" | "skipped";
            /**
             * Reasons
             * @default []
             */
            reasons: string[];
            /** Error */
            error?: string | null;
        };
        /** AreaDecision */
        AreaDecision: {
            /** Version */
            version: string;
            /**
             * Decision
             * @enum {string}
             */
            decision: "confirm" | "skip";
        };
        /** ArrangeGroup */
        ArrangeGroup: {
            /** Key */
            key: string;
            /** Pages */
            pages: components["schemas"]["PageSelection-Input"][];
        };
        /**
         * ArrangeScan
         * @description A processed scan's pages after the teacher moved some.
         */
        ArrangeScan: {
            /** Expected Revision */
            expected_revision: number;
            /** Groups */
            groups: components["schemas"]["ArrangeGroup"][];
            /** Excluded Pages */
            excluded_pages?: number[];
        };
        /** Assignment */
        Assignment: {
            /** Id */
            id: string;
            /** Title */
            title: string;
        };
        /** AssignmentInput */
        AssignmentInput: {
            /** Qa Markdown */
            qa_markdown: string;
        };
        /** AssignmentLayout */
        AssignmentLayout: {
            /** Pages */
            pages: number;
            /** Page Size */
            page_size: [
                number,
                number
            ];
            header: components["schemas"]["LayoutBox"];
            /** Questions */
            questions: components["schemas"]["LayoutQuestion"][];
            /** Line Height */
            line_height: number;
        };
        /** AssignmentOutline */
        AssignmentOutline: {
            /** Version */
            version: string;
            /** Versions */
            versions: string[];
            /** Versions With Template */
            versions_with_template: string[];
            /** Versions With Regions */
            versions_with_regions: string[];
            /**
             * Versions With Own Pdf
             * @description The versions printed from a PDF the teacher uploaded.
             * @default []
             */
            versions_with_own_pdf: string[];
            template: components["schemas"]["TemplateInfo"] | null;
            outline: components["schemas"]["Outline"];
            /** Revision */
            revision: string;
            lock: components["schemas"]["OutlineLock"] | null;
            writing?: components["schemas"]["WritingOverlay"] | null;
            submissions: components["schemas"]["VersionSubmissions"] | null;
            recut: components["schemas"]["RecutStatus"] | null;
            /** Style Id */
            style_id?: string | null;
            area_check?: components["schemas"]["AreaCheck"] | null;
            /**
             * Unchecked Versions
             * @default []
             */
            unchecked_versions: string[];
            /**
             * Can Find Areas
             * @default false
             */
            can_find_areas: boolean;
        };
        /** AssignmentPDFInput */
        AssignmentPDFInput: {
            /** Qa Markdown */
            qa_markdown: string;
            /** Version */
            version?: string | null;
            /** Style Id */
            style_id?: string | null;
        };
        /** AssignmentQuestionStatistics */
        AssignmentQuestionStatistics: {
            /** Prompt */
            prompt: string;
            /** Parent Id */
            parent_id: string | null;
            /** Parent Prompt */
            parent_prompt: string | null;
            /** Submission Id */
            submission_id: number | null;
            scores: components["schemas"]["QuestionStatistics"];
        };
        /**
         * AssignmentSaved
         * @description The Answers & rubric page's Save: on a graded assignment,
         *     how many stored answers took the new key and how many grades changed.
         */
        AssignmentSaved: {
            /** Id */
            id: string;
            /** Title */
            title: string;
            /**
             * Refreshed
             * @default 0
             */
            refreshed: number;
            /**
             * Regraded
             * @default 0
             */
            regraded: number;
        };
        /** AssignmentStyleInfo */
        AssignmentStyleInfo: {
            /** Id */
            id: string;
            /** Name */
            name: string;
            /** Page Size */
            page_size: [
                number,
                number
            ];
            /** Page Url */
            page_url: string | null;
            header: components["schemas"]["StyleBoxModel"] | null;
            name_field: components["schemas"]["StyleBoxModel"] | null;
            student_id_field: components["schemas"]["StyleBoxModel"] | null;
            title: components["schemas"]["StyleBoxModel"] | null;
            boxes: components["schemas"]["AnswerBoxModel"];
            built_header?: components["schemas"]["BuiltHeaderModel"] | null;
            /**
             * Font
             * @default serif
             * @enum {string}
             */
            font: "serif" | "times" | "helvetica" | "courier";
        };
        /** AssignmentStyleUpdate */
        AssignmentStyleUpdate: {
            /** Name */
            name: string;
            boxes: components["schemas"]["AnswerBoxModel"];
            built_header?: components["schemas"]["BuiltHeaderModel"] | null;
            /** Font */
            font?: ("serif" | "times" | "helvetica" | "courier") | null;
        };
        /** AssignmentSummary */
        AssignmentSummary: {
            /** Id */
            id: string;
            /** Title */
            title: string;
            /** Question Count */
            question_count: number | null;
            /** Possible Points */
            possible_points: number | null;
            /** Version Count */
            version_count: number;
            /** Submission Count */
            submission_count: number;
            /** Graded Submission Count */
            graded_submission_count: number;
            /** Response Count */
            response_count: number;
            /** Graded Response Count */
            graded_response_count: number;
            /** Average Percent */
            average_percent: number | null;
        };
        /** AssignmentUpdate */
        AssignmentUpdate: {
            /** Qa Markdown */
            qa_markdown: string;
            /** Expected Qa Markdown */
            expected_qa_markdown: string;
            question_edits?: components["schemas"]["QuestionEdits"] | null;
        };
        /** AssignmentVersionStatistics */
        AssignmentVersionStatistics: {
            /** Version */
            version: string | null;
            scores: components["schemas"]["QuestionStatistics"];
            /** Partial Count */
            partial_count: number;
            /** Ungraded Count */
            ungraded_count: number;
            /** Questions */
            questions: components["schemas"]["AssignmentQuestionStatistics"][];
        };
        /** AssistantCopiesDeleted */
        AssistantCopiesDeleted: {
            /** Deleted */
            deleted: number;
            /** Freed Bytes */
            freed_bytes: number;
            /** Lines */
            lines: string[];
        };
        /** AssistantCopy */
        AssistantCopy: {
            /** Name */
            name: string;
            /** Path */
            path: string;
            /**
             * Purpose
             * @enum {string}
             */
            purpose: "grading" | "rubrics";
            /** Students */
            students: number;
            /** Ungraded */
            ungraded: number;
            /** Graded By Agent */
            graded_by_agent: number;
            /** Open Suggestions */
            open_suggestions: number;
            /** Size Bytes */
            size_bytes: number;
            /** Finished */
            finished: boolean;
            /** Mcp Setup */
            mcp_setup: string;
        };
        /** AssistantKeyFolder */
        AssistantKeyFolder: {
            /** Name */
            name: string;
            /** Path */
            path: string;
            /** Has Key */
            has_key: boolean;
        };
        /**
         * AssistantLeftovers
         * @description What the "grading is done" offer needs: no copy is inspected, only sized.
         */
        AssistantLeftovers: {
            /** All Graded */
            all_graded: boolean;
            /** Copies */
            copies: number;
            /** Size Bytes */
            size_bytes: number;
        };
        /** AssistantLines */
        AssistantLines: {
            /** Lines */
            lines: string[];
            /**
             * Grades
             * @default 0
             */
            grades: number;
            /**
             * Requests
             * @default 0
             */
            requests: number;
            /**
             * Readings
             * @default 0
             */
            readings: number;
            /**
             * Copy Deleted
             * @default false
             */
            copy_deleted: boolean;
            /**
             * Freed Bytes
             * @default 0
             */
            freed_bytes: number;
        };
        /** AssistantOverview */
        AssistantOverview: {
            /** Title */
            title: string;
            /** Submission Count */
            submission_count: number;
            /** Unanswered */
            unanswered: number;
            /** Rubric Gaps */
            rubric_gaps: number;
            /** Can Grade */
            can_grade: boolean;
            /** Can Draft Rubrics */
            can_draft_rubrics: boolean;
            /** Key File */
            key_file: string | null;
            /** Output Dir */
            output_dir: string;
            /** Copies */
            copies: components["schemas"]["AssistantCopy"][];
            /**
             * Copies Size Bytes
             * @default 0
             */
            copies_size_bytes: number;
            /** Key Folders */
            key_folders: components["schemas"]["AssistantKeyFolder"][];
            prompts: components["schemas"]["AssistantPrompts"];
            /**
             * Assistant Fenced
             * @description Whether an assistant is kept inside its folder on this system. False on Windows, where Claude Code has no sandbox: the teacher must then confirm before a folder is made (confirm_unfenced).
             */
            assistant_fenced: boolean;
        };
        /** AssistantPrompts */
        AssistantPrompts: {
            /** Grading */
            grading: string;
            /** Rubrics */
            rubrics: string;
            /** Key */
            key: string;
        };
        /** AssistantSuggestion */
        AssistantSuggestion: {
            /** Id */
            id: string;
            /** Kind */
            kind: string;
            /** Question */
            question: string;
            /** Version */
            version: string;
            /** Message */
            message: string;
            /** Fix */
            fix: string;
            /** Fixable */
            fixable: boolean;
            /** Decision */
            decision: string;
        };
        /** AuthStatus */
        AuthStatus: {
            /** Enabled */
            enabled: boolean;
            user?: components["schemas"]["AuthUser"] | null;
            /**
             * Admin
             * @default false
             */
            admin: boolean;
            /** Role */
            role?: ("instructor" | "grader") | null;
        };
        /** AuthUser */
        AuthUser: {
            /** Id */
            id: string;
            /** Email */
            email: string;
            /** Name */
            name: string;
        };
        /** BalancePointsInput */
        BalancePointsInput: {
            /** Questions */
            questions: components["schemas"]["BalanceQuestion"][];
            /** Target */
            target: number;
            /**
             * Mode
             * @default proportional
             * @enum {string}
             */
            mode: "proportional" | "even";
        };
        /** BalancePointsResult */
        BalancePointsResult: {
            /** Questions */
            questions: components["schemas"]["BalancedQuestion"][];
        };
        /** BalanceQuestion */
        BalanceQuestion: {
            /** Points */
            points: number;
            /** Parts */
            parts?: number[];
            /**
             * Pinned
             * @default false
             */
            pinned: boolean;
        };
        /** BalancedQuestion */
        BalancedQuestion: {
            /** Points */
            points: number;
            /** Parts */
            parts: (number)[];
        };
        /** BuiltHeaderModel */
        BuiltHeaderModel: {
            /** Rows */
            rows: components["schemas"]["HeaderRowModel"][];
            /**
             * @default {
             *       "numbers": "page_of",
             *       "position": "center",
             *       "text": ""
             *     }
             */
            footer: components["schemas"]["PageFooterModel"];
        };
        /** CanvasAssignmentInfo */
        CanvasAssignmentInfo: {
            /** Id */
            id: number;
            /** Name */
            name: string;
            /** Points Possible */
            points_possible: number | null;
        };
        /** CanvasConnect */
        CanvasConnect: {
            /** Base Url */
            base_url: string;
            /** Token */
            token: string;
        };
        /** CanvasConnected */
        CanvasConnected: {
            status: components["schemas"]["CanvasStatus"];
            /** Account */
            account: string;
        };
        /** CanvasCourseInfo */
        CanvasCourseInfo: {
            /** Id */
            id: number;
            /** Name */
            name: string;
            /** Course Code */
            course_code: string;
        };
        /** CanvasGradeRow */
        CanvasGradeRow: {
            /** Submission Id */
            submission_id: number;
            /** Student Id */
            student_id: string;
            /** Student Name */
            student_name: string;
            /** Total */
            total: number;
            /** Raw Total */
            raw_total: number;
            /** Possible */
            possible: number;
            /**
             * Status
             * @enum {string}
             */
            status: "ready" | "ungraded" | "no-id" | "unconfirmed" | "off-roster" | "same-student" | "ai-unconfirmed";
            /** Reason */
            reason: string;
            /**
             * Held Back
             * @default 0
             */
            held_back: number;
            /**
             * Sent
             * @default no
             * @enum {string}
             */
            sent: "no" | "same" | "changed";
        };
        /** CanvasGradesPreview */
        CanvasGradesPreview: {
            /** Grades */
            grades: components["schemas"]["CanvasGradeRow"][];
            /** Ready */
            ready: number;
            /** Curved */
            curved: boolean;
            /**
             * Held Back
             * @default 0
             */
            held_back: number;
            /**
             * Already Sent
             * @default 0
             */
            already_sent: number;
            /**
             * Changed Since Sent
             * @default 0
             */
            changed_since_sent: number;
            /**
             * Ai Unconfirmed
             * @description Papers held back because the AI or an assistant gave a score that no person confirmed.
             * @default 0
             */
            ai_unconfirmed: number;
        };
        /** CanvasImportJob */
        CanvasImportJob: {
            /**
             * Status
             * @default starting
             * @enum {string}
             */
            status: "starting" | "running" | "cancelling" | "done" | "failed" | "cancelled";
            /**
             * Message
             * @default
             */
            message: string;
            /** Students */
            students?: components["schemas"]["CanvasImportStudent"][];
            /** Skipped Files */
            skipped_files?: string[];
        };
        /** CanvasImportStudent */
        CanvasImportStudent: {
            /** Canvas Name */
            canvas_name: string;
            /** Student Name */
            student_name: string | null;
            /** Late */
            late: boolean;
            /**
             * Outcome
             * @enum {string}
             */
            outcome: "queued" | "unmatched" | "skipped";
            /**
             * Reason
             * @default
             */
            reason: string;
        };
        /** CanvasPostFailure */
        CanvasPostFailure: {
            /** Student */
            student: string;
            /** Error */
            error: string;
        };
        /** CanvasPostInput */
        CanvasPostInput: {
            /** Course Id */
            course_id: number;
            /** Assignment Id */
            assignment_id: number;
            /**
             * Partial
             * @default false
             */
            partial: boolean;
            /**
             * Attach Feedback
             * @default false
             */
            attach_feedback: boolean;
            /**
             * Confirm Send
             * @default false
             */
            confirm_send: boolean;
            /**
             * Grades Only
             * @default false
             */
            grades_only: boolean;
            /**
             * Resend Unchanged
             * @default false
             */
            resend_unchanged: boolean;
        };
        /** CanvasPostJob */
        CanvasPostJob: {
            /**
             * Status
             * @default starting
             * @enum {string}
             */
            status: "starting" | "running" | "cancelling" | "done" | "failed" | "cancelled";
            /**
             * Message
             * @default
             */
            message: string;
            /**
             * Total
             * @default 0
             */
            total: number;
            /**
             * Done
             * @default 0
             */
            done: number;
            /**
             * Posted
             * @default 0
             */
            posted: number;
            /**
             * Not Ready
             * @default 0
             */
            not_ready: number;
            /**
             * Skipped Unchanged
             * @default 0
             */
            skipped_unchanged: number;
            /** Failures */
            failures?: components["schemas"]["CanvasPostFailure"][];
        };
        /** CanvasStatus */
        CanvasStatus: {
            /** Base Url */
            base_url: string;
            /** Token Saved */
            token_saved: boolean;
            /** Can Configure */
            can_configure: boolean;
        };
        /**
         * ChangeRequest
         * @description A grader's change to a grade someone else gave, waiting for an instructor.
         */
        ChangeRequest: {
            /** Id */
            id: number;
            /** Assignment Id */
            assignment_id: string;
            /** Submission Id */
            submission_id: number;
            /** Question Id */
            question_id: string;
            /** Requested By */
            requested_by: string;
            /** Graded By */
            graded_by: string;
            /** Created */
            created: string;
            /**
             * Status
             * @enum {string}
             */
            status: "pending" | "approved" | "dismissed";
            /** Rubric Labels */
            rubric_labels: string[];
            /** Points Awarded */
            points_awarded: number | null;
            /**
             * Score Mode
             * @enum {string}
             */
            score_mode: "rubric" | "manual";
            /** Analysis */
            analysis: string;
            /**
             * Current Rubric Labels
             * @default []
             */
            current_rubric_labels: string[];
            /** Current Points */
            current_points?: number | null;
            /** Decided By */
            decided_by?: string | null;
        };
        /** ChooseProvider */
        ChooseProvider: {
            /** Provider */
            provider: string;
            /**
             * Accept Cloud
             * @default false
             */
            accept_cloud: boolean;
        };
        /** ConsentInfo */
        ConsentInfo: {
            /** Title */
            title: string;
            /** Paragraphs */
            paragraphs: string[];
            /** Leaves Machine */
            leaves_machine: string[];
            /** Accept Label */
            accept_label: string;
        };
        /**
         * CourseChecks
         * @description The course's remembered choices about finding and checking answer areas and splits.
         */
        CourseChecks: {
            /**
             * Answer Areas
             * @default ask
             * @enum {string}
             */
            answer_areas: "ask" | "find" | "draw";
            /**
             * Check Answer Areas
             * @default ask
             * @enum {string}
             */
            check_answer_areas: "ask" | "always" | "skip_when_clean";
            /**
             * Check Splits
             * @default always
             * @enum {string}
             */
            check_splits: "always" | "skip_when_clean";
        };
        /**
         * CourseChecksUpdate
         * @description Only the fields given change.
         */
        CourseChecksUpdate: {
            /** Answer Areas */
            answer_areas?: ("ask" | "find" | "draw") | null;
            /** Check Answer Areas */
            check_answer_areas?: ("ask" | "always" | "skip_when_clean") | null;
            /** Check Splits */
            check_splits?: ("always" | "skip_when_clean") | null;
        };
        /** CourseDetails */
        CourseDetails: {
            /** Number */
            number: string;
            /** Name */
            name?: string | null;
            /** Term */
            term?: ("winter" | "spring" | "summer" | "fall") | null;
            /** Year */
            year?: number | null;
        };
        /**
         * CoursePoints
         * @description The course's point defaults for new questions, and its usual total.
         *
         *     New questions start at `default_points` with the standard rubric, whose
         *     partial credit takes `partial_fraction` of the points off. `target_total`,
         *     when set, is what the assignment editor offers to balance the points to.
         */
        CoursePoints: {
            /**
             * Default Points
             * @default 10
             */
            default_points: number;
            /**
             * Partial Fraction
             * @default 0.5
             */
            partial_fraction: number;
            /** Target Total */
            target_total?: number | null;
        };
        /**
         * CoursePointsUpdate
         * @description Only the fields given change; `target_total: null` clears the usual total.
         */
        CoursePointsUpdate: {
            /** Default Points */
            default_points?: number | null;
            /** Partial Fraction */
            partial_fraction?: number | null;
            /** Target Total */
            target_total?: number | null;
        };
        /**
         * CreatedKey
         * @description For an assignment with no questions yet: the whole key the file makes.
         */
        CreatedKey: {
            /** Markdown */
            markdown: string;
            /** Rows */
            rows: components["schemas"]["CreatedRow"][];
        };
        /** CreatedRow */
        CreatedRow: {
            /** Label */
            label: string;
            /** Answers */
            answers: string[];
            /** Points */
            points: number | null;
        };
        /** DocumentEdit */
        DocumentEdit: {
            /** Title */
            title: string;
            /** Instructions */
            instructions: string;
            /** Date */
            date?: string | null;
            /** Time Limit */
            time_limit?: string | null;
            /** Versions */
            versions?: components["schemas"]["VersionEdit"][] | null;
            /** Question Orders */
            question_orders?: components["schemas"]["QuestionOrder"][] | null;
            /**
             * Show Date
             * @description Whether the date is printed. Left out or null: unchanged.
             */
            show_date?: boolean | null;
            /**
             * Show Time Limit
             * @description Whether the time limit is printed. Left out or null: unchanged.
             */
            show_time_limit?: boolean | null;
            /**
             * Subtitle
             * @description Text printed right below the title; empty removes it. Left out or null: unchanged.
             */
            subtitle?: string | null;
            /**
             * Page Numbers
             * @description How pages are numbered: number ("3"), page ("Page 3"), page_of ("Page 3 of 5") or none. Left out or null: unchanged.
             */
            page_numbers?: ("number" | "page" | "page_of" | "none") | null;
            /**
             * Footer
             * @description One line of text at the bottom of every page; empty removes it. Left out or null: unchanged.
             */
            footer?: string | null;
            /**
             * Heading
             * @description Text printed above the title; empty removes it. Left out or null: unchanged.
             */
            heading?: string | null;
            /**
             * Heading Image
             * @description A picture above the title; an empty src removes it. Left out or null: unchanged.
             */
            heading_image?: components["schemas"]["QAImage"] | null;
            /**
             * Instructions Image
             * @description A picture by the instructions; an empty src removes it. Left out or null: unchanged.
             */
            instructions_image?: components["schemas"]["QAPlacedImage"] | null;
            /**
             * Blank Pages
             * @description Extra answer pages, 0 to 20; 0 removes them. Left out or null: unchanged.
             */
            blank_pages?: number | null;
            /**
             * Formula Sheet
             * @description The path a formula sheet upload returned; empty removes it. Left out or null: unchanged.
             */
            formula_sheet?: string | null;
            /**
             * Name Position
             * @description Where students write their name and ID: center (under the title), left or right (that top corner of page 1). Left out or null: unchanged.
             */
            name_position?: ("center" | "left" | "right") | null;
            /**
             * Cover Page
             * @description Whether page 1 is a cover page, with the questions from page 2. Left out or null: unchanged.
             */
            cover_page?: boolean | null;
        };
        /** DraftJob */
        DraftJob: {
            /**
             * Status
             * @default starting
             * @enum {string}
             */
            status: "starting" | "running" | "cancelling" | "done" | "failed" | "cancelled";
            /**
             * Message
             * @default
             */
            message: string;
            /** Questions */
            questions: components["schemas"]["QuestionRun"][];
        };
        /** DraftPlan */
        DraftPlan: {
            /** Images */
            images: number;
            /** Calls */
            calls: number;
            /** Provider */
            provider: string;
            /** Confirm */
            confirm: string | null;
        };
        /** DuplicateAssignment */
        DuplicateAssignment: {
            /** Title */
            title: string;
        };
        /** FeedbackJob */
        FeedbackJob: {
            /** Assignment Id */
            assignment_id: string;
            /** Submission Id */
            submission_id: number;
            /** Generation */
            generation: number;
            /**
             * Status
             * @enum {string}
             */
            status: "pending" | "running" | "ready" | "failed";
            /** Error */
            error: string;
            /** Artifact */
            artifact: string | null;
            /**
             * Not Before
             * @default 0
             */
            not_before: number;
        };
        /** GradeEdit */
        GradeEdit: {
            /**
             * Request Id
             * Format: uuid
             */
            request_id: string;
            /** Expected Context Revision */
            expected_context_revision: string;
            /** Expected Revision */
            expected_revision: string;
            /** Rubric Labels */
            rubric_labels: string[];
            /** Analysis */
            analysis: string;
            /**
             * Score Mode
             * @default rubric
             * @enum {string}
             */
            score_mode: "rubric" | "manual";
            /** Points Awarded */
            points_awarded?: number | null;
            /**
             * Confirm Assigned
             * @default false
             */
            confirm_assigned: boolean;
        };
        /** GradeSaveResult */
        GradeSaveResult: {
            answer: components["schemas"]["Answer"];
        };
        /** GradebookColumnInfo */
        GradebookColumnInfo: {
            /** Heading */
            heading: string;
            /** Title */
            title: string;
            /** Canvas Id */
            canvas_id: string;
        };
        /** GradebookResult */
        GradebookResult: {
            /** Csv */
            csv: string;
            /** Filename */
            filename: string;
            /** Column */
            column: string;
            /** Created */
            created: boolean;
            /** Filled */
            filled: number;
            /** Without Grade */
            without_grade: number;
            /** Not In Gradebook */
            not_in_gradebook: string[];
            /** Zero Matched */
            zero_matched?: string[];
        };
        /** HTTPValidationError */
        HTTPValidationError: {
            /** Detail */
            detail?: components["schemas"]["ValidationError"][];
        };
        /** HandwritingChoice */
        HandwritingChoice: {
            /** Local Model For Handwriting */
            local_model_for_handwriting: boolean;
        };
        /** HeaderRowModel */
        HeaderRowModel: {
            /**
             * Kind
             * @default text
             * @enum {string}
             */
            kind: "text" | "name_id" | "line" | "space";
            /**
             * Left
             * @default
             */
            left: string;
            /**
             * Center
             * @default
             */
            center: string;
            /**
             * Right
             * @default
             */
            right: string;
            /**
             * Size
             * @default 11
             */
            size: number;
            /**
             * Layout
             * @default stacked
             * @enum {string}
             */
            layout: "stacked" | "side_by_side";
            /**
             * Name Label
             * @default Name
             */
            name_label: string;
            /**
             * Id Label
             * @default Student ID
             */
            id_label: string;
            /**
             * Student Id
             * @default true
             */
            student_id: boolean;
        };
        /** UpdateCheck */
        UpdateCheck: {
            /** Current Version */
            current_version: string;
            /** Latest Version */
            latest_version: string;
            /** Newer */
            newer: boolean;
            /** Download Url */
            download_url: string | null;
            /** Release Url */
            release_url: string;
        };
        /** UpdateInstall */
        UpdateInstall: {
            /**
             * Available
             * @description Whether this GraderCraft can replace itself: the desktop app, with an update key built in.
             */
            available: boolean;
            /**
             * Status
             * @enum {string}
             */
            status: "idle" | "downloading" | "installing" | "failed";
            /**
             * Version
             * @description The version being installed, once known.
             */
            version: string | null;
            /**
             * Downloaded
             * @description Bytes downloaded so far.
             */
            downloaded: number;
            /**
             * Total
             * @description Bytes to download, when known.
             */
            total: number | null;
            /**
             * Message
             * @description Why the last update failed; empty otherwise.
             */
            message: string;
            /**
             * Busy
             * @description What is running now and would be interrupted, in words for the person. An update starts only when this is empty.
             */
            busy: string[];
        };
        /** HealthCheck */
        HealthCheck: {
            /** Name */
            name: string;
            /**
             * Status
             * @enum {string}
             */
            status: "ready" | "degraded" | "broken" | "unknown";
            /** Detail */
            detail: string;
            /** Impact */
            impact: string;
            /** Fix */
            fix: string;
        };
        /** HealthReport */
        HealthReport: {
            /**
             * Status
             * @enum {string}
             */
            status: "ready" | "degraded" | "broken" | "unknown";
            /** Checks */
            checks: components["schemas"]["HealthCheck"][];
            /** Platform */
            platform: string;
        };
        /** IdentityCandidate */
        IdentityCandidate: {
            /** Student Id */
            student_id: string;
            /** Name */
            name: string;
        };
        /** ImportReview */
        ImportReview: {
            /**
             * Source
             * @enum {string}
             */
            source: "key" | "questions" | "list" | "table";
            /** Rows */
            rows?: components["schemas"]["ReviewRow"][];
            /** Unmatched */
            unmatched?: components["schemas"]["UnmatchedRow"][];
            /** Problems */
            problems?: string[];
            create?: components["schemas"]["CreatedKey"] | null;
        };
        /** KeyCheckResult */
        KeyCheckResult: {
            /** Errors */
            errors: string[];
            /** Warnings */
            warnings: string[];
            /** Problems */
            problems: components["schemas"]["KeyProblem"][];
        };
        /**
         * KeyProblem
         * @description What `check_key` found wrong with one question (or part) of the key.
         */
        KeyProblem: {
            /** Question Id */
            question_id: string;
            /** Version */
            version?: string | null;
            /** Message */
            message: string;
        };
        /**
         * LayoutBox
         * @description A box on one page, each side a fraction (0 to 1) of the page from the top-left corner.
         */
        LayoutBox: {
            /** Page */
            page: number;
            /** X */
            x: number;
            /** Y */
            y: number;
            /** Width */
            width: number;
            /** Height */
            height: number;
        };
        /** LayoutPart */
        LayoutPart: {
            /** Id */
            id: string;
            box: components["schemas"]["LayoutBox"];
            text_box: components["schemas"]["LayoutBox"];
            space_box?: components["schemas"]["LayoutBox"] | null;
            /** Space Lines */
            space_lines?: number | null;
            /** Space */
            space?: number | "rest" | null;
        };
        /** LayoutQuestion */
        LayoutQuestion: {
            /** Id */
            id: string;
            box: components["schemas"]["LayoutBox"];
            text_box: components["schemas"]["LayoutBox"];
            space_box?: components["schemas"]["LayoutBox"] | null;
            /** Space Lines */
            space_lines?: number | null;
            /** Space */
            space?: number | "rest" | null;
            /** Parts */
            parts: components["schemas"]["LayoutPart"][];
        };
        /** MakeCopy */
        MakeCopy: {
            /**
             * Purpose
             * @default grading
             * @enum {string}
             */
            purpose: "grading" | "rubrics";
            /** Questions */
            questions?: string[];
            /**
             * With Graded
             * @default false
             */
            with_graded: boolean;
            /**
             * Confirm Unfenced
             * @description The teacher confirmed that they know the assistant is not fenced on this system (AssistantOverview.assistant_fenced is false). Without it, such a system refuses with 422.
             * @default false
             */
            confirm_unfenced: boolean;
        };
        /** NewAssignmentStyle */
        NewAssignmentStyle: {
            /** Name */
            name: string;
            /** Page */
            page?: string | null;
            header?: components["schemas"]["StyleBoxModel"] | null;
            name_field?: components["schemas"]["StyleBoxModel"] | null;
            student_id_field?: components["schemas"]["StyleBoxModel"] | null;
            title?: components["schemas"]["StyleBoxModel"] | null;
            /**
             * @default {
             *       "label": "standard",
             *       "space": "blank",
             *       "border": false
             *     }
             */
            boxes: components["schemas"]["AnswerBoxModel"];
            built_header?: components["schemas"]["BuiltHeaderModel"] | null;
            /**
             * Font
             * @default serif
             * @enum {string}
             */
            font: "serif" | "times" | "helvetica" | "courier";
        };
        /** NewVersion */
        NewVersion: {
            /** Label */
            label: string;
            /** Copy From */
            copy_from?: string | null;
        };
        /** Outline */
        Outline: {
            /** Questions */
            questions?: components["schemas"]["OutlineQuestion"][];
            name_box?: components["schemas"]["RegionBox"] | null;
            id_box?: components["schemas"]["RegionBox"] | null;
        };
        /** OutlineLock */
        OutlineLock: {
            /**
             * Scope
             * @enum {string}
             */
            scope: "questions" | "outline";
            /** Reason */
            reason: string;
        };
        /** OutlinePart */
        OutlinePart: {
            /** Title */
            title: string;
            /** Points */
            points: number;
            /** Boxes */
            boxes?: components["schemas"]["RegionBox"][];
            /** Id */
            id?: string | null;
        };
        /** OutlineQuestion */
        OutlineQuestion: {
            /** Title */
            title: string;
            /** Points */
            points: number;
            /** Boxes */
            boxes?: components["schemas"]["RegionBox"][];
            /** Id */
            id?: string | null;
            /** Parts */
            parts?: components["schemas"]["OutlinePart"][];
        };
        /** OutlineUpdate */
        OutlineUpdate: {
            /**
             * Version
             * @default
             */
            version: string;
            /** Revision */
            revision: string;
            outline: components["schemas"]["Outline"];
        };
        /** PageFooterModel */
        PageFooterModel: {
            /**
             * Numbers
             * @default page_of
             * @enum {string}
             */
            numbers: "number" | "page" | "page_of";
            /**
             * Position
             * @default center
             * @enum {string}
             */
            position: "left" | "center" | "right";
            /**
             * Text
             * @default
             */
            text: string;
        };
        /**
         * PageMatch
         * @description What a scanned page was recognised as: its version ("" when the
         *     assignment has one) and printed page, each None when not clear.
         */
        PageMatch: {
            /** Version */
            version: string | null;
            /** Printed Page */
            printed_page: number | null;
        };
        /** PageSelection */
        "PageSelection-Input": {
            /** Number */
            number: number;
            /**
             * Rotation
             * @default 0
             * @enum {integer}
             */
            rotation: 0 | 90 | 180 | 270;
        };
        /** PageSelection */
        "PageSelection-Output": {
            /** Number */
            number: number;
            /**
             * Rotation
             * @default 0
             * @enum {integer}
             */
            rotation: 0 | 90 | 180 | 270;
        };
        /** ProcessScan */
        ProcessScan: {
            /** Expected Revision */
            expected_revision: number;
            /**
             * Acknowledge Findings
             * @default false
             */
            acknowledge_findings: boolean;
            /** Assignment Version */
            assignment_version?: string | null;
            /** Group Versions */
            group_versions?: {
                [key: string]: string | null;
            };
        };
        /** ProviderInfo */
        ProviderInfo: {
            /** Name */
            name: string;
            /** Label */
            label: string;
            /** Summary */
            summary: string;
            /** Host */
            host: string;
            /** Cloud */
            cloud: boolean;
            /** Status */
            status: string;
            /** In Use */
            in_use: boolean;
            /** Needs Key */
            needs_key: boolean;
            /** Key Source */
            key_source: string;
            /** Removable */
            removable: boolean;
            /** Credential Command */
            credential_command: boolean;
            consent?: components["schemas"]["ConsentInfo"] | null;
        };
        /** QAChoice */
        QAChoice: {
            /** Label */
            label: string;
            /** Text */
            text: string;
        };
        /** QACode */
        QACode: {
            /** Text */
            text: string;
            /**
             * Language
             * @default
             */
            language: string;
        };
        /** QADocument */
        QADocument: {
            /** Questions */
            questions: components["schemas"]["QAQuestion"][];
            /** Title */
            title?: string | null;
            /** Instructions */
            instructions?: string | null;
            /** Continued Page Header */
            continued_page_header?: string | null;
            /** Versions */
            versions?: string[];
            /** Version Questions */
            version_questions?: {
                [key: string]: components["schemas"]["QAQuestion"][];
            };
            /**
             * Questions Start Page
             * @default 1
             */
            questions_start_page: number;
            /** Date */
            date?: string | null;
            /** Time Limit */
            time_limit?: string | null;
            /**
             * Show Date
             * @description False when the date is not printed; left out when it is.
             */
            show_date?: boolean;
            /**
             * Show Time Limit
             * @description False when the time limit is not printed; left out when it is.
             */
            show_time_limit?: boolean;
            /**
             * Subtitle
             * @description Text printed right below the title, one or more lines.
             */
            subtitle?: string | null;
            /**
             * Page Numbers
             * @description How pages are numbered; left out when it is number ("3"), the default.
             * @enum {string}
             */
            page_numbers?: "number" | "page" | "page_of" | "none";
            /**
             * Footer
             * @description One line of text at the bottom of every page.
             */
            footer?: string | null;
            /**
             * Heading
             * @description Text printed above the title, one or more lines.
             */
            heading?: string | null;
            /**
             * Heading Image
             * @description A picture printed above the title.
             */
            heading_image?: components["schemas"]["QAImage"] | null;
            /**
             * Instructions Image
             * @description A picture printed by the instructions.
             */
            instructions_image?: components["schemas"]["QAPlacedImage"] | null;
            /**
             * Blank Pages
             * @description How many extra answer pages follow the questions (0 to 20); left out for none.
             */
            blank_pages?: number;
            /**
             * Formula Sheet
             * @description The PDF printed at the end, such as assets/<name>.pdf.
             */
            formula_sheet?: string | null;
            /**
             * Name Position
             * @description Where students write their name and ID; left out when it is center, under the title.
             * @enum {string}
             */
            name_position?: "center" | "left" | "right";
            /**
             * Cover Page
             * @description True when page 1 is a cover page; left out when it is not.
             */
            cover_page?: boolean;
        };
        /** QAErrorLocation */
        QAErrorLocation: {
            /** Line */
            line?: number | null;
            /**
             * Version
             * @default
             */
            version: string;
            /** Question Path */
            question_path?: number[];
            /** Rubric Path */
            rubric_path?: number[] | null;
        };
        /** QAImage */
        QAImage: {
            /** Src */
            src: string;
            /**
             * Alt
             * @default
             */
            alt: string;
            /**
             * Width
             * @default 60
             */
            width: number;
            /**
             * Draw
             * @description Students draw on this picture (for example blank axes to sketch on), so the answer box includes it and the drawing reaches the grader. Only for a question's pictures; false when left out.
             * @default false
             */
            draw: boolean;
        };
        /** QALineNote */
        QALineNote: {
            /** Line */
            line: number;
            /**
             * Kind
             * @enum {string}
             */
            kind: "continuation" | "ignored";
            /** Message */
            message: string;
        };
        /** QAPreview */
        QAPreview: {
            document: components["schemas"]["QADocument"];
            /** Warnings */
            warnings: string[];
            /** Notes */
            notes: components["schemas"]["QALineNote"][];
        };
        /** QAQuestion */
        QAQuestion: {
            /** Id */
            id: string;
            /** Prompt */
            prompt: string;
            /** Points */
            points: number;
            /** Answers */
            answers?: string[];
            /** Choices */
            choices?: components["schemas"]["QAChoice"][];
            /** Correct Choice Label */
            correct_choice_label?: string | null;
            /**
             * Correct Choice Labels
             * @default []
             */
            correct_choice_labels: string[];
            /**
             * Select All
             * @description Marked select all that apply, also while no choice is correct yet. Left out when false.
             */
            select_all?: boolean;
            /** Rubric */
            rubric?: components["schemas"]["QARubricItem-Output"][];
            /** Images */
            images?: components["schemas"]["QAImage"][];
            code?: components["schemas"]["QACode"] | null;
            /** Answer Images */
            answer_images?: components["schemas"]["QAImage"][];
            answer_code?: components["schemas"]["QACode"] | null;
            /** Subquestions */
            subquestions?: components["schemas"]["QASubquestion"][];
            /**
             * Outcomes
             * @default []
             */
            outcomes: string[];
            /** Space */
            space?: number | "rest" | null;
            /**
             * New Page
             * @default false
             */
            new_page: boolean;
            /** Source Line */
            source_line?: number | null;
        };
        /** QARubricItem */
        "QARubricItem-Input": {
            /** Label */
            label: string;
            /** Points Delta */
            points_delta?: number | null;
            /** Notes */
            notes?: string[];
            /** Subitems */
            subitems?: components["schemas"]["QARubricItem-Input"][];
            /** Default Comment */
            default_comment?: string | null;
            /** Source Line */
            source_line?: number | null;
            /**
             * Group
             * @description A named group of criteria under Partially Correct: its label is the group's name, its criteria are its subitems and it has no points. Left out for any other item.
             */
            group?: boolean;
            /**
             * Pick One
             * @description Only one criterion of this group may be chosen. Left out when several may.
             */
            pick_one?: boolean;
        };
        /** QARubricItem */
        "QARubricItem-Output": {
            /** Label */
            label: string;
            /** Points Delta */
            points_delta?: number | null;
            /** Notes */
            notes?: string[];
            /** Subitems */
            subitems?: components["schemas"]["QARubricItem-Output"][];
            /** Default Comment */
            default_comment?: string | null;
            /** Source Line */
            source_line?: number | null;
            /**
             * Group
             * @description A named group of criteria under Partially Correct: its label is the group's name, its criteria are its subitems and it has no points. Left out for any other item.
             */
            group?: boolean;
            /**
             * Pick One
             * @description Only one criterion of this group may be chosen. Left out when several may.
             */
            pick_one?: boolean;
        };
        /** QASubquestion */
        QASubquestion: {
            /** Id */
            id: string;
            /** Prompt */
            prompt: string;
            /** Points */
            points: number;
            /** Label */
            label?: string | null;
            /** Answers */
            answers?: string[];
            /** Choices */
            choices?: components["schemas"]["QAChoice"][];
            /** Correct Choice Label */
            correct_choice_label?: string | null;
            /**
             * Correct Choice Labels
             * @default []
             */
            correct_choice_labels: string[];
            /**
             * Select All
             * @description Marked select all that apply, also while no choice is correct yet. Left out when false.
             */
            select_all?: boolean;
            /** Rubric */
            rubric?: components["schemas"]["QARubricItem-Output"][];
            /** Images */
            images?: components["schemas"]["QAImage"][];
            code?: components["schemas"]["QACode"] | null;
            /** Answer Images */
            answer_images?: components["schemas"]["QAImage"][];
            answer_code?: components["schemas"]["QACode"] | null;
            /**
             * Outcomes
             * @default []
             */
            outcomes: string[];
            /** Space */
            space?: number | "rest" | null;
            /**
             * New Page
             * @default false
             */
            new_page: boolean;
            /** Source Line */
            source_line?: number | null;
        };
        /** Question */
        Question: {
            /** Id */
            id: string;
            /** Prompt */
            prompt: string;
            /** Possible Points */
            possible_points: number;
            /**
             * Question Type
             * @enum {string}
             */
            question_type: "free_response" | "multiple_choice" | "multiple_answer" | "numeric";
            /** Expected Answers */
            expected_answers: string[];
            /** Rubric */
            rubric: components["schemas"]["RubricOption"][];
            /**
             * Images
             * @default []
             */
            images: components["schemas"]["QuestionImage"][];
            /**
             * Answer Images
             * @default []
             */
            answer_images: components["schemas"]["QuestionImage"][];
            answer_code?: components["schemas"]["QuestionCode"] | null;
        };
        /**
         * QuestionAssignments
         * @description Question id -> the staff email it is assigned to; unassigned ones are left out.
         */
        QuestionAssignments: {
            /** Assignments */
            assignments: {
                [key: string]: string;
            };
            /**
             * People
             * @default []
             */
            people: string[];
        };
        /** QuestionAssignmentsUpdate */
        QuestionAssignmentsUpdate: {
            /** Assignments */
            assignments: {
                [key: string]: string;
            };
        };
        /**
         * QuestionCode
         * @description Code shown to graders: `text` is kept exactly, `language` may be empty.
         */
        QuestionCode: {
            /** Text */
            text: string;
            /**
             * Language
             * @default
             */
            language: string;
        };
        /** QuestionEdit */
        QuestionEdit: {
            /** Source Line */
            source_line: number;
            /** Prompt */
            prompt: string;
            /** Points */
            points: number;
            /** Answers */
            answers: string[];
            /** Rubric */
            rubric: components["schemas"]["QARubricItem-Input"][];
            /** Choices */
            choices?: components["schemas"]["QAChoice"][] | null;
            /** Correct Choice Labels */
            correct_choice_labels?: string[] | null;
            /**
             * Select All
             * @description Whether the question is marked select all that apply. Null leaves it as it is.
             */
            select_all?: boolean | null;
            /** Version */
            version?: string | null;
            /**
             * Remove
             * @default false
             */
            remove: boolean;
            /** Images */
            images?: components["schemas"]["QAImage"][] | null;
            code?: components["schemas"]["QACode"] | null;
            /** Answer Images */
            answer_images?: components["schemas"]["QAImage"][] | null;
            answer_code?: components["schemas"]["QACode"] | null;
            /** Space */
            space?: number | "rest" | "auto" | null;
            /** New Page */
            new_page?: boolean | null;
            /** Parent Source Line */
            parent_source_line?: number | null;
            /**
             * From Parent
             * @default false
             */
            from_parent: boolean;
        };
        /**
         * QuestionEdits
         * @description The question editor's edits, as sent to `/drafts/edit`, against the
         *     saved answer key: how a save that adds, removes or reorders questions says
         *     which question each one came from, so the boxes follow.
         */
        QuestionEdits: {
            /** Edits */
            edits: components["schemas"]["QuestionEdit"][];
            metadata?: components["schemas"]["DocumentEdit"] | null;
        };
        /**
         * QuestionImage
         * @description A picture shown with a question; `src` is its answer-key path.
         */
        QuestionImage: {
            /** Src */
            src: string;
            /**
             * Alt
             * @default
             */
            alt: string;
        };
        /** QuestionOrder */
        QuestionOrder: {
            /** Version */
            version: string;
            /** Source Lines */
            source_lines: number[];
            /** Parent Source Line */
            parent_source_line?: number | null;
        };
        /** QuestionRun */
        QuestionRun: {
            /** Question Id */
            question_id: string;
            /**
             * Status
             * @default queued
             * @enum {string}
             */
            status: "queued" | "reading" | "drafting" | "done" | "skipped" | "stopped";
            /**
             * Done
             * @default 0
             */
            done: number;
            /**
             * Total
             * @default 0
             */
            total: number;
            /**
             * Read
             * @default 0
             */
            read: number;
            /**
             * Unreadable
             * @default 0
             */
            unreadable: number;
            /**
             * Drafted
             * @default 0
             */
            drafted: number;
            /**
             * Low Confidence
             * @default 0
             */
            low_confidence: number;
            /**
             * Errors
             * @default 0
             */
            errors: number;
            /**
             * Skipped
             * @default 0
             */
            skipped: number;
        };
        /** QuestionStatistics */
        QuestionStatistics: {
            /** Question Id */
            question_id: string;
            /** Possible Points */
            possible_points: number;
            /** Total Submissions */
            total_submissions: number;
            /** Graded Count */
            graded_count: number;
            /** Ungraded Count */
            ungraded_count: number;
            /** Average */
            average: number | null;
            /** Median */
            median: number | null;
            /** Std Dev */
            std_dev: number | null;
            /** Minimum */
            minimum: number | null;
            /** Maximum */
            maximum: number | null;
            /** Q1 */
            q1: number | null;
            /** Q3 */
            q3: number | null;
            /** Average Percent */
            average_percent: number | null;
            /** Full Credit Count */
            full_credit_count: number;
            /** Zero Score Count */
            zero_score_count: number;
            /** Buckets */
            buckets: components["schemas"]["ScoreBucket"][];
        };
        /** ReadAnswersInput */
        ReadAnswersInput: {
            /**
             * Reader
             * @default ai
             * @enum {string}
             */
            reader: "tesseract" | "ai";
            /**
             * Send To Cloud
             * @default false
             */
            send_to_cloud: boolean;
        };
        /** ReadJob */
        ReadJob: {
            /**
             * Status
             * @default starting
             * @enum {string}
             */
            status: "starting" | "running" | "cancelling" | "done" | "failed" | "cancelled";
            /**
             * Reader
             * @enum {string}
             */
            reader: "tesseract" | "ai";
            /**
             * Message
             * @default
             */
            message: string;
            /**
             * Total
             * @default 0
             */
            total: number;
            /**
             * Done
             * @default 0
             */
            done: number;
            /**
             * Read
             * @default 0
             */
            read: number;
            /**
             * Unreadable
             * @default 0
             */
            unreadable: number;
            /**
             * Skipped
             * @default 0
             */
            skipped: number;
        };
        /**
         * ReadPlan
         * @description What a run would read, and with what.
         */
        ReadPlan: {
            /** Unread */
            unread: number;
            /** Students */
            students: number;
            /** Tesseract Problem */
            tesseract_problem: string | null;
            /** Ai Provider */
            ai_provider: string | null;
            /** Ai Problem */
            ai_problem: string | null;
            /**
             * Handwriting Ai
             * @default true
             */
            handwriting_ai: boolean;
            /** Confirm */
            confirm: string | null;
        };
        /** RecutFailure */
        RecutFailure: {
            /** Submission Id */
            submission_id: number;
            /** Student Name */
            student_name: string;
            /** Error */
            error: string;
        };
        /** RecutStatus */
        RecutStatus: {
            /** Done */
            done: number;
            /** Remaining */
            remaining: number;
            /** Failures */
            failures: components["schemas"]["RecutFailure"][];
        };
        /** RegionBox */
        RegionBox: {
            /** Page */
            page: number;
            /** Bbox */
            bbox: [
                number,
                number,
                number,
                number
            ];
        };
        /** RegradeClose */
        RegradeClose: {
            /**
             * Reply
             * @default
             */
            reply: string;
        };
        /** RegradeRecord */
        RegradeRecord: {
            /** Reason */
            reason: string;
        };
        /** RegradeRequest */
        RegradeRequest: {
            /** Id */
            id: number;
            /** Assignment Id */
            assignment_id: string;
            /** Submission Id */
            submission_id: number;
            /** Question Id */
            question_id: string;
            /** Reason */
            reason: string;
            /** Recorded By */
            recorded_by: string | null;
            /** Recorded At */
            recorded_at: string;
            /**
             * Status
             * @enum {string}
             */
            status: "open" | "resolved" | "denied";
            /** Reply */
            reply: string;
            /** Closed By */
            closed_by: string | null;
            /** Closed At */
            closed_at: string | null;
        };
        /**
         * RemovalInfo
         * @description What goes with a submission, for the confirm dialog.
         */
        RemovalInfo: {
            /** Submission Id */
            submission_id: number;
            /** Student Name */
            student_name: string;
            /** Student Id */
            student_id: string;
            /** Answers */
            answers: number;
            /** Graded */
            graded: number;
            /** Open Regrades */
            open_regrades: number;
            /** Sent To Canvas */
            sent_to_canvas: boolean;
            /** From Scan */
            from_scan: boolean;
        };
        /** RemovedInfo */
        RemovedInfo: {
            /** Submission Id */
            submission_id: number;
            /** Student Name */
            student_name: string;
            /** Student Id */
            student_id: string;
            /** Graded */
            graded: number;
            /** Removed By */
            removed_by: string | null;
            /** Removed At */
            removed_at: string;
            /** From Scan */
            from_scan: boolean;
            /** Can Undo */
            can_undo: boolean;
            /**
             * Why Not
             * @default
             */
            why_not: string;
        };
        /**
         * ReviewRow
         * @description One question or part of the key, and what the file says about it.
         */
        ReviewRow: {
            /** Question Id */
            question_id: string;
            /** Version */
            version: string | null;
            /** Label */
            label: string;
            /**
             * Status
             * @enum {string}
             */
            status: "new" | "changed" | "unchanged" | "not_in_file";
            /** Before Answers */
            before_answers: string[];
            /** After Answers */
            after_answers: string[];
            /** Before Points */
            before_points: number;
            /** File Points */
            file_points?: number | null;
            /** Rubric */
            rubric?: components["schemas"]["QARubricItem-Output"][] | null;
            /** Rubric Before */
            rubric_before?: string[];
            /** Rubric After */
            rubric_after?: string[];
            /** Problem */
            problem?: string | null;
        };
        /** ReviewScan */
        ReviewScan: {
            /** Expected Revision */
            expected_revision: number;
            /** Groups */
            groups: components["schemas"]["PageSelection-Input"][][];
            /** Excluded Pages */
            excluded_pages?: number[];
        };
        /** RosterImport */
        RosterImport: {
            /** Added */
            added: components["schemas"]["StudentDetails"][];
            /** Updated */
            updated: components["schemas"]["RosterUpdate"][];
            /** Unchanged */
            unchanged: number;
            /** Problems */
            problems: components["schemas"]["RosterProblem"][];
            /** Fingerprint */
            fingerprint: string;
        };
        /** RosterMatches */
        RosterMatches: {
            /** Matched */
            matched: number;
            /** Ambiguous */
            ambiguous: number;
            /** Unmatched */
            unmatched: number;
        };
        /** RosterProblem */
        RosterProblem: {
            /** Row */
            row?: number | null;
            /** Message */
            message: string;
        };
        /** RosterStudent */
        RosterStudent: {
            /** Student Id */
            student_id: string;
            /** Name */
            name: string;
        };
        /** RosterUpdate */
        RosterUpdate: {
            before: components["schemas"]["StudentDetails"];
            after: components["schemas"]["StudentDetails"];
        };
        /** RubricDraftInput */
        RubricDraftInput: {
            /** Version */
            version?: string | null;
            /** Answers */
            answers?: string[] | null;
            /** Expected Answers */
            expected_answers: string[];
            /**
             * Send To Cloud
             * @default false
             */
            send_to_cloud: boolean;
        };
        /** RubricDraftResult */
        RubricDraftResult: {
            /** Rubric */
            rubric: components["schemas"]["QARubricItem-Output"][];
            /** Rationale */
            rationale: string;
            /** Sample Count */
            sample_count: number;
            /** Student Count */
            student_count: number;
        };
        /**
         * RubricEdit
         * @description One question's rubric as the editor leaves it, and as it found it.
         *
         *     `expected_rubric` is what the editor opened; the edit is refused if the
         *     question's rubric is no longer that, so two people (or the browser and
         *     two tabs) cannot silently overwrite each other.
         */
        RubricEdit: {
            /** Version */
            version?: string | null;
            /** Rubric */
            rubric: components["schemas"]["QARubricItem-Input"][];
            /** Expected Rubric */
            expected_rubric: components["schemas"]["QARubricItem-Input"][];
            /** Answers */
            answers?: string[] | null;
            /** Expected Answers */
            expected_answers?: string[] | null;
        };
        /** RubricEditResult */
        RubricEditResult: {
            /** Changed */
            changed: boolean;
            /**
             * Regraded
             * @default 0
             */
            regraded: number;
            /**
             * Problems
             * @default []
             */
            problems: string[];
        };
        /** RubricOption */
        RubricOption: {
            /** Label */
            label: string;
            /** Points Delta */
            points_delta: number;
            /**
             * Kind
             * @enum {string}
             */
            kind: "correct" | "partial" | "incorrect" | "bonus";
            /**
             * Selection Mode
             * @enum {string}
             */
            selection_mode: "exclusive" | "checklist";
            /** Default Comment */
            default_comment: string | null;
            /**
             * Group
             * @description The group this criterion is in, such as Syntax; left out when it is in none.
             */
            group?: string | null;
            /**
             * Pick One
             * @description Only one criterion of its group may be chosen. Left out when several may.
             */
            pick_one?: boolean;
        };
        /**
         * SavedArrangement
         * @description How a processed scan's pages were arranged before a move (for Undo).
         */
        SavedArrangement: {
            /** Groups */
            groups: {
                [key: string]: components["schemas"]["PageSelection-Output"][];
            };
            /** Excluded Pages */
            excluded_pages: number[];
        };
        /** ScanBatch */
        ScanBatch: {
            /** Id */
            id: string;
            /** Filename */
            filename: string;
            /** Sha256 */
            sha256: string;
            /** Page Count */
            page_count: number;
            /** Created At */
            created_at: string;
            /**
             * Status
             * @default uploaded
             * @enum {string}
             */
            status: "uploaded" | "checking" | "review" | "queued" | "processing" | "ready" | "failed" | "removed";
            /**
             * Revision
             * @default 1
             */
            revision: number;
            /**
             * Mode
             * @default fixed
             * @enum {string}
             */
            mode: "automatic" | "fixed" | "printed" | "individual";
            /** Pages Per Submission */
            pages_per_submission: number | null;
            /** Groups */
            groups: components["schemas"]["ScanGroup"][];
            /** Excluded Pages */
            excluded_pages: number[];
            /** Findings */
            findings: components["schemas"]["ScanFinding"][];
            /**
             * Message
             * @default Choose how to separate this scan.
             */
            message: string;
            /**
             * Started
             * @default false
             */
            started: boolean;
            /** Assignment Version */
            assignment_version: string | null;
            /** Template Scores */
            template_scores: {
                [key: string]: {
                    [key: string]: number[];
                };
            };
            /** Undo Arrangements */
            undo_arrangements: components["schemas"]["SavedArrangement"][];
            /**
             * Page Matches
             * @description Per scanned page, by the same rules the crop uses, so
             *     the page organizer can label each page without repeating them.
             */
            readonly page_matches: {
                [key: string]: components["schemas"]["PageMatch"];
            };
        };
        /**
         * ScanFinding
         * @description Something the scan check found. `pages` is empty when it is about the whole scan. `turn` is the rotation that puts turned pages right; `order` is a paper's pages in their right order, empty when that is not certain. `must_check` findings are confirmed before submissions are made.
         */
        ScanFinding: {
            /**
             * Kind
             * @enum {string}
             */
            kind: "turned" | "page_order" | "coarse" | "cut_off" | "page_count" | "blank";
            /**
             * Severity
             * @enum {string}
             */
            severity: "high" | "medium" | "low";
            /** Detail */
            detail: string;
            /** Pages */
            pages: number[];
            /** Turn */
            turn: (0 | 90 | 180 | 270) | null;
            /** Order */
            order: number[];
            /** Must Check */
            must_check: boolean;
        };
        /** ScanGroup */
        ScanGroup: {
            /** Key */
            key: string;
            /** Pages */
            pages: components["schemas"]["PageSelection-Output"][];
            /** Submission Id */
            submission_id: number | null;
            /** Scan Warnings */
            scan_warnings: string[];
            /**
             * Error
             * @default
             */
            error: string;
            /** Assignment Version */
            assignment_version: string | null;
            /** Matched Version */
            matched_version: string | null;
            student: components["schemas"]["RosterStudent"] | null;
            /** Student Matched */
            student_matched?: boolean;
            /** Removed Submission */
            removed_submission: number | null;
            /**
             * Late
             * @description Its submission is made with the late mark.
             */
            late?: boolean;
            /**
             * Additional
             * @description Added although its student already had a submission.
             */
            additional?: boolean;
        };
        /** ScanList */
        ScanList: {
            /** Batches */
            batches: components["schemas"]["ScanBatch"][];
            /**
             * Max File Bytes
             * @default 262144000
             */
            max_file_bytes: number;
            /**
             * Max Pages
             * @default 3000
             */
            max_pages: number;
        };
        /** ScanRevision */
        ScanRevision: {
            /** Expected Revision */
            expected_revision: number;
        };
        /** ScanSetup */
        ScanSetup: {
            /** Versions */
            versions: components["schemas"]["VersionPages"][];
            /** Split Automatically */
            split_automatically: boolean;
            /** Check Splits */
            check_splits: ("always" | "skip_when_clean") | null;
            /**
             * Course Check Splits
             * @enum {string}
             */
            course_check_splits: "always" | "skip_when_clean";
            /** Pages */
            pages: number | null;
            /** Reason */
            reason: string;
        };
        /**
         * ScanSetupUpdate
         * @description Only the fields given change. `check_splits: null` follows the course
         *     again; a version's `pages_per_student: null` uses its template's count.
         */
        ScanSetupUpdate: {
            /** Split Automatically */
            split_automatically?: boolean | null;
            /** Check Splits */
            check_splits?: ("always" | "skip_when_clean") | null;
            /** Pages Per Student */
            pages_per_student?: {
                [key: string]: number | null;
            } | null;
        };
        /** ScoreBucket */
        ScoreBucket: {
            /** Label */
            label: string;
            /** Count */
            count: number;
        };
        /** ServiceChoice */
        ServiceChoice: {
            /** Name */
            name: string;
            /** Label */
            label: string;
            /** Summary */
            summary: string;
            /** Setup Hint */
            setup_hint: string;
            /** Host */
            host: string;
            /** Key Url */
            key_url: string;
            /** Needs Key */
            needs_key: boolean;
            /** Installed */
            installed: boolean;
            /** Unavailable */
            unavailable: string;
        };
        /** Staff */
        Staff: {
            /**
             * Domains
             * @description Where email addresses must be; empty allows any.
             */
            domains: string[];
            /** Admins */
            admins: string[];
            /** Staff */
            staff: components["schemas"]["StaffMember"][];
        };
        /** StaffEmail */
        StaffEmail: {
            /** Email */
            email: string;
        };
        /** StaffMember */
        StaffMember: {
            /** Email */
            email: string;
            /**
             * Role
             * @enum {string}
             */
            role: "instructor" | "grader";
        };
        /** Student */
        Student: {
            /** Sid */
            sid: string;
            /**
             * First Name
             * @default
             */
            first_name: string;
            /**
             * Last Name
             * @default
             */
            last_name: string;
            /** Email */
            email?: string | null;
            /** Id */
            id: string;
            /** Revision */
            revision: number;
        };
        /**
         * StudentChange
         * @description A roster student after an edit, and what the edit did beyond the roster.
         *
         *     Submissions already matched to the student (they carry the student's ID)
         *     follow a changed name or ID, so the roster and the graded work never
         *     name the same person two ways. `renamed` counts them. `problems` is for
         *     a folder session, where each one is also a file that has to be written.
         */
        StudentChange: {
            /** Sid */
            sid: string;
            /**
             * First Name
             * @default
             */
            first_name: string;
            /**
             * Last Name
             * @default
             */
            last_name: string;
            /** Email */
            email?: string | null;
            /** Id */
            id: string;
            /** Revision */
            revision: number;
            /**
             * Renamed
             * @default 0
             */
            renamed: number;
            /**
             * Problems
             * @default []
             */
            problems: string[];
        };
        /** StudentDetails */
        StudentDetails: {
            /** Sid */
            sid: string;
            /**
             * First Name
             * @default
             */
            first_name: string;
            /**
             * Last Name
             * @default
             */
            last_name: string;
            /** Email */
            email?: string | null;
        };
        /** StudentEdit */
        StudentEdit: {
            /** Sid */
            sid: string;
            /**
             * First Name
             * @default
             */
            first_name: string;
            /**
             * Last Name
             * @default
             */
            last_name: string;
            /** Email */
            email?: string | null;
            /** Expected Revision */
            expected_revision: number;
        };
        /** StudentUpdate */
        StudentUpdate: {
            /** Student Name */
            student_name: string;
            /** Student Id */
            student_id: string;
        };
        /** StudentSuggestionCreate */
        StudentSuggestionCreate: {
            /** Student Name */
            student_name: string;
            /** Student Id */
            student_id: string;
            /** Reason */
            reason: string;
        };
        /**
         * StudentSuggestion
         * @description Another student suggested for a paper that has one, waiting for an instructor.
         */
        StudentSuggestion: {
            /** Id */
            id: number;
            /** Assignment Id */
            assignment_id: string;
            /** Submission Id */
            submission_id: number;
            /** Current Name */
            current_name: string;
            /** Current Id */
            current_id: string;
            /** Student Name */
            student_name: string;
            /** Student Id */
            student_id: string;
            /** Reason */
            reason: string;
            /** Suggested By */
            suggested_by: string;
            /** Created */
            created: string;
            /**
             * Status
             * @enum {string}
             */
            status: "pending" | "approved" | "dismissed";
            /** Decided By */
            decided_by: string | null;
            /**
             * Outdated
             * @description The paper got another student since; it can no longer be approved.
             */
            outdated: boolean;
        };
        /** StyleBoxModel */
        StyleBoxModel: {
            /** X */
            x: number;
            /** Y */
            y: number;
            /** Width */
            width: number;
            /** Height */
            height: number;
        };
        /**
         * StylePage
         * @description The first page of an uploaded blank assignment, ready to mark.
         */
        StylePage: {
            /** Page */
            page: string;
            /** Page Size */
            page_size: [
                number,
                number
            ];
            /** Page Url */
            page_url: string;
        };
        /**
         * StylePreview
         * @description A style to draw before it is saved, on a sample assignment or the given one.
         */
        StylePreview: {
            /**
             * Name
             * @default Preview
             */
            name: string;
            /** Page */
            page?: string | null;
            header?: components["schemas"]["StyleBoxModel"] | null;
            name_field?: components["schemas"]["StyleBoxModel"] | null;
            student_id_field?: components["schemas"]["StyleBoxModel"] | null;
            title?: components["schemas"]["StyleBoxModel"] | null;
            /**
             * @default {
             *       "label": "standard",
             *       "space": "blank",
             *       "border": false
             *     }
             */
            boxes: components["schemas"]["AnswerBoxModel"];
            built_header?: components["schemas"]["BuiltHeaderModel"] | null;
            /**
             * Font
             * @default serif
             * @enum {string}
             */
            font: "serif" | "times" | "helvetica" | "courier";
            /** Qa Markdown */
            qa_markdown?: string | null;
            /** Version */
            version?: string | null;
        };
        /** Submission */
        Submission: {
            /**
             * Student Name
             * @default
             */
            student_name: string;
            /**
             * Student Id
             * @default
             */
            student_id: string;
            /** Id */
            id: number;
            /** Version */
            version: string | null;
            /** Name Image Url */
            name_image_url: string | null;
            /** Id Image Url */
            id_image_url: string | null;
            /** Match Percent */
            match_percent: number | null;
            /**
             * Read From Page
             * @default false
             */
            read_from_page: boolean;
            /** Candidates */
            candidates: components["schemas"]["IdentityCandidate"][];
            /** Question Scores */
            question_scores: {
                [key: string]: number | null;
            };
            /** Pages Changed */
            pages_changed?: string[];
            /** Key Changed */
            key_changed?: string[];
            /** Regrades Open */
            regrades_open?: string[];
            /**
             * Own Paper
             * @description The student wrote on their own paper: unchecked while only GraderCraft says so.
             */
            own_paper?: ("unchecked" | "checked") | null;
            /**
             * Late
             * @description Turned in late. A label only: it never changes a score.
             * @default false
             */
            late: boolean;
        };
        /** TemplateInfo */
        TemplateInfo: {
            /** Filename */
            filename: string;
            /** Sha256 */
            sha256: string;
            /** Page Count */
            page_count: number;
        };
        /** TestProvider */
        TestProvider: {
            /**
             * Confirm Send
             * @default false
             */
            confirm_send: boolean;
        };
        /** TestResult */
        TestResult: {
            /** Ok */
            ok: boolean;
            /** Lines */
            lines: string[];
        };
        /** UnmatchedRow */
        UnmatchedRow: {
            /** Label */
            label: string;
            /** Answers */
            answers: string[];
            /** Points */
            points: number | null;
            /** Reason */
            reason: string;
            /** Line */
            line?: number | null;
        };
        /** UploadedImage */
        UploadedImage: {
            /** Src */
            src: string;
            /** Url */
            url: string;
        };
        /** UseKey */
        UseKey: {
            /** Name */
            name: string;
            /** Key File */
            key_file?: ("update" | "leave") | null;
            /**
             * Replace
             * @default false
             */
            replace: boolean;
        };
        /** ValidationError */
        ValidationError: {
            /** Location */
            loc: (string | number)[];
            /** Message */
            msg: string;
            /** Error Type */
            type: string;
            /** Input */
            input?: unknown;
            /** Context */
            ctx?: Record<string, never>;
        };
        /** VersionEdit */
        VersionEdit: {
            /** Key */
            key: string;
            /** Original Label */
            original_label: string | null;
            /** Label */
            label: string;
        };
        /** VersionPages */
        VersionPages: {
            /** Version */
            version: string;
            /** Template Pages */
            template_pages: number | null;
            /** Generated */
            generated: boolean;
            /** Pages Per Student */
            pages_per_student: number | null;
            /** Pages */
            pages: number | null;
        };
        /** VersionSubmissions */
        VersionSubmissions: {
            /** Count */
            count: number;
            /** Rematchable */
            rematchable: number;
            /** Graded */
            graded: {
                [key: string]: number;
            };
        };
        /**
         * Viewer
         * @description Who this request comes from, as the service sees it.
         */
        Viewer: {
            /** Login */
            login: string;
            /**
             * Role
             * @enum {string}
             */
            role: "instructor" | "grader";
            /** Owner */
            owner: string;
            /** May Change Others */
            may_change_others: boolean;
        };
        /** VisualEditInput */
        VisualEditInput: {
            /** Qa Markdown */
            qa_markdown: string;
            /** Edits */
            edits: components["schemas"]["QuestionEdit"][];
            metadata?: components["schemas"]["DocumentEdit"] | null;
        };
        /** VisualEditResult */
        VisualEditResult: {
            /** Qa Markdown */
            qa_markdown: string;
            preview: components["schemas"]["QAPreview"] | null;
            /** Validation Error */
            validation_error: string | null;
            validation_location?: components["schemas"]["QAErrorLocation"] | null;
        };
        /** WorkspaceInfo */
        WorkspaceInfo: {
            /** Id */
            id: string;
            course: components["schemas"]["CourseDetails"];
            /** Actor */
            actor: string;
            /** Event Cursor */
            event_cursor: number;
        };
        /** WritingOverlay */
        WritingOverlay: {
            /** Revision */
            revision: string;
            /** Submissions */
            submissions: number;
        };
        /** BrowseRequest */
        BrowseRequest: {
            /** Path */
            path: string;
            /**
             * Purpose
             * @default assignment
             * @enum {string}
             */
            purpose: "assignment" | "course" | "courses";
        };
        /** ChosenFolder */
        ChosenFolder: {
            /** Path */
            path: string | null;
        };
        /** ComputerDetails */
        ComputerDetails: {
            /** App Version */
            app_version: string;
            /** Os Name */
            os_name: string;
            /** Os Version */
            os_version: string;
            /** Architecture */
            architecture: string;
            /** Computer Name */
            computer_name: string | null;
            /** Processor */
            processor: string | null;
            /** Cores */
            cores: number | null;
            /** Physical Cores */
            physical_cores: number | null;
            /** Memory Bytes */
            memory_bytes: number | null;
            /** Tesseract Version */
            tesseract_version: string | null;
            /** Courses Folder */
            courses_folder: string;
            /** Disk Free Bytes */
            disk_free_bytes: number | null;
            /** Disk Total Bytes */
            disk_total_bytes: number | null;
        };
        /** CopyJob */
        CopyJob: {
            /** Id */
            id: string;
            /** Workspace Id */
            workspace_id: string;
            /**
             * Status
             * @enum {string}
             */
            status: "saving" | "ready" | "failed";
            /** Message */
            message: string;
            /**
             * Filename
             * @default
             */
            filename: string;
            /**
             * Size
             * @default 0
             */
            size: number;
            /**
             * Encrypted
             * @default false
             */
            encrypted: boolean;
            /**
             * Missing
             * @default 0
             */
            missing: number;
            /**
             * Remember Error
             * @default
             */
            remember_error: string;
        };
        /** CourseForm */
        CourseForm: {
            /** Number */
            number: string;
            /** Name */
            name: string;
            /** Term */
            term?: ("winter" | "spring" | "summer" | "fall") | null;
            /** Year */
            year?: number | null;
        };
        /** CourseStorage */
        CourseStorage: {
            /** Folder */
            folder: string;
            /** Path */
            path: string;
            /** Is Default */
            is_default: boolean;
            /** Warning */
            warning?: string | null;
        };
        /** CourseStorageDetails */
        CourseStorageDetails: {
            /** Id */
            id: string;
            /** Available */
            available: boolean;
            /** Folder */
            folder: string;
            /** Can Show Folder */
            can_show_folder: boolean;
            /**
             * Database Bytes
             * @default 0
             */
            database_bytes: number;
            /**
             * Scans Bytes
             * @default 0
             */
            scans_bytes: number;
            /**
             * Files Bytes
             * @default 0
             */
            files_bytes: number;
            /**
             * Feedback Bytes
             * @default 0
             */
            feedback_bytes: number;
            /**
             * Other Bytes
             * @default 0
             */
            other_bytes: number;
            /**
             * Total Bytes
             * @default 0
             */
            total_bytes: number;
            /**
             * File Count
             * @default 0
             */
            file_count: number;
            /**
             * Assignments
             * @default 0
             */
            assignments: number;
            /**
             * Submissions
             * @default 0
             */
            submissions: number;
            /** Disk Free Bytes */
            disk_free_bytes?: number | null;
        };
        /** DeleteCourse */
        DeleteCourse: {
            /** Number */
            number: string;
        };
        /** FolderCheckRequest */
        FolderCheckRequest: {
            /** Path */
            path: string;
            /**
             * Purpose
             * @default course
             * @enum {string}
             */
            purpose: "course" | "courses" | "move";
            /** Workspace Id */
            workspace_id?: string | null;
        };
        /** FolderCheckResult */
        FolderCheckResult: {
            /** Path */
            path: string;
            /** Folder */
            folder: string;
            /** Problem */
            problem?: string | null;
            /** Warning */
            warning?: string | null;
        };
        /** FolderContentsModel */
        FolderContentsModel: {
            /** Path */
            path: string;
            /** Name */
            name: string;
            /** Files */
            files: components["schemas"]["FolderFileModel"][];
            /** Truncated */
            truncated: boolean;
        };
        /** FolderFileModel */
        FolderFileModel: {
            /** Name */
            name: string;
            /** Size */
            size: number;
            /**
             * Kind
             * @enum {string}
             */
            kind: "blank" | "scan" | "roster" | "answer_key" | "style" | "other";
            /** Detail */
            detail: string;
            /** Pages */
            pages?: number | null;
            /**
             * Version
             * @description The version this blank assignment is for, in a downloaded folder.
             */
            version?: string;
        };
        /** FolderFileRequest */
        FolderFileRequest: {
            /** Path */
            path: string;
            /** Name */
            name: string;
        };
        /** FolderRequest */
        FolderRequest: {
            /** Path */
            path: string;
        };
        /** FreedSpace */
        FreedSpace: {
            /** Bytes */
            bytes: number;
        };
        /** MoveCourse */
        MoveCourse: {
            /** Folder */
            folder: string;
        };
        /** NewCourse */
        NewCourse: {
            /** Number */
            number: string;
            /** Name */
            name: string;
            /** Term */
            term?: ("winter" | "spring" | "summer" | "fall") | null;
            /** Year */
            year?: number | null;
            /** Folder */
            folder?: string | null;
        };
        /** NextTermCourse */
        NextTermCourse: {
            /** Number */
            number: string;
            /** Name */
            name: string;
            /** Term */
            term?: ("winter" | "spring" | "summer" | "fall") | null;
            /** Year */
            year?: number | null;
            /** Folder */
            folder?: string | null;
            /** Assignment Ids */
            assignment_ids?: string[] | null;
        };
        /** OpenCopy */
        OpenCopy: {
            /** Passphrase */
            passphrase?: string | null;
        };
        /** SaveCopy */
        SaveCopy: {
            /** Passphrase */
            passphrase?: string | null;
            /**
             * Remember
             * @default false
             */
            remember: boolean;
        };
        /** ServerInfo */
        ServerInfo: {
            /** Id */
            id: string;
            /**
             * Can Quit
             * @default false
             */
            can_quit: boolean;
            /**
             * Can Open Folders
             * @default false
             */
            can_open_folders: boolean;
            /**
             * Code
             * @default
             */
            code: string;
            /** Busy */
            busy?: string[];
        };
        /** SetCourseStorage */
        SetCourseStorage: {
            /** Path */
            path?: string | null;
        };
        /** SuggestRequest */
        SuggestRequest: {
            /**
             * Number
             * @default
             */
            number: string;
            /** Name */
            name?: string | null;
            /** Term */
            term?: ("winter" | "spring" | "summer" | "fall") | null;
            /** Year */
            year?: number | null;
        };
        /** SuggestedFolder */
        SuggestedFolder: {
            /** Path */
            path: string;
            /** Folder */
            folder: string;
        };
        /** UploadedCopy */
        UploadedCopy: {
            /** Id */
            id: string;
            /** Filename */
            filename: string;
            /** Locked */
            locked: boolean;
            /** Remembered */
            remembered: boolean;
        };
        /** WorkspaceSummary */
        WorkspaceSummary: {
            /** Number */
            number: string;
            /** Name */
            name?: string | null;
            /** Term */
            term?: ("winter" | "spring" | "summer" | "fall") | null;
            /** Year */
            year?: number | null;
            /** Id */
            id: string;
            /** Url */
            url: string;
            /** Last Opened */
            last_opened: string | null;
            /** Available */
            available: boolean;
        };
        /**
         * PasswordSignIn
         * @description `next`: where to go after signing in; only a path on this server is followed.
         */
        PasswordSignIn: {
            /** Email */
            email: string;
            /** Password */
            password: string;
            /** Next */
            next?: string | null;
        };
        /** AcceptInvite */
        AcceptInvite: {
            /** Token */
            token: string;
            /** Password */
            password: string;
        };
        /**
         * SignedIn
         * @description Who signed in, and the page to open now (a path on this server).
         */
        SignedIn: {
            user: components["schemas"]["AuthUser"];
            /** Next */
            next: string;
        };
        /** InviteRequest */
        InviteRequest: {
            /** Email */
            email: string;
        };
        /**
         * Invite
         * @description `path` is `/auth/invite#<token>`: put the address people use to reach this server in front of it. The token is shown only here.
         */
        Invite: {
            /** Email */
            email: string;
            /** Path */
            path: string;
            /** Expires At */
            expires_at: string;
            /**
             * Address
             * @description The address set for links to this server; null to use the one the browser is at.
             */
            address: string | null;
        };
        /** NeedsLook */
        NeedsLook: {
            /**
             * Reason
             * @enum {string}
             */
            reason: "own-paper" | "pages-missing" | "version-unknown" | "no-student-id" | "off-roster" | "regrade-open" | "unreadable" | "ai-unconfirmed" | "odd-student-id" | "no-name" | "identity-unsure" | "reading-unsure" | "all-zero" | "key-changed" | "page-moved" | "no-paper" | "empty-answer" | "no-place" | "ungraded";
            /**
             * Severity
             * @enum {string}
             */
            severity: "high" | "medium" | "low";
            /**
             * Detail
             * @description Why, in plain words, without the student's name or ID.
             */
            detail: string;
            /**
             * Submission Id
             * @description The paper; null for a student on the roster who has none.
             */
            submission_id: number | null;
            /**
             * Question Ids
             * @description The answers it is about; empty when it is about the whole paper or its student.
             */
            question_ids: string[];
            /** Student Name */
            student_name: string;
            /** Student Id */
            student_id: string;
        };
        /** FolderKeyAssignment */
        FolderKeyAssignment: {
            /** Id */
            id: string;
            /** Title */
            title: string;
            /** Picture Problems */
            picture_problems: string[];
        };
        /** HandBackExample */
        HandBackExample: {
            /**
             * Submission Id
             * @description The paper; null for a student on the roster who has none.
             */
            submission_id: number | null;
            /**
             * Question Ids
             * @description The answers it is about; empty when it is about the whole paper.
             */
            question_ids: string[];
            /** Student Name */
            student_name: string;
            /** Student Id */
            student_id: string;
        };
        /** HandBackProblem */
        HandBackProblem: {
            /**
             * Kind
             * @enum {string}
             */
            kind: "blocking" | "warning";
            /**
             * Reason
             * @enum {string}
             */
            reason: "ungraded" | "no-student-id" | "odd-student-id" | "off-roster" | "duplicate-student-id" | "identity-unsure" | "unreadable" | "ai-unconfirmed" | "key-changed" | "no-paper" | "regrade-open";
            /**
             * Count
             * @description How many answers, papers or students have it, as the text says.
             */
            count: number;
            /**
             * Students
             * @description How many different students it affects.
             */
            students: number;
            /**
             * Detail
             * @description In plain words, without any name or ID.
             */
            detail: string;
            /**
             * Question Ids
             * @description The questions involved; empty when the problem is not about answers.
             */
            question_ids: string[];
            /**
             * Examples
             * @description Up to three, the lowest paper numbers first.
             */
            examples: components["schemas"]["HandBackExample"][];
            /**
             * More
             * @description How many papers (or students without one) have it beyond the examples.
             */
            more: number;
        };
        /** HandBackCheck */
        HandBackCheck: {
            /**
             * Ready
             * @description No blocking problem, and there is a paper to hand back.
             */
            ready: boolean;
            /** Papers */
            papers: number;
            /** Graded Answers */
            graded_answers: number;
            /** Total Answers */
            total_answers: number;
            /**
             * Problems
             * @description Blocking problems first, then warnings.
             */
            problems: components["schemas"]["HandBackProblem"][];
        };
        /** KeyProof */
        KeyProof: {
            /** Proof */
            proof: string;
        };
        /** MakeKeyFolder */
        MakeKeyFolder: {
            /**
             * Confirm Unfenced
             * @default false
             */
            confirm_unfenced: boolean;
        };
        /** PaperPlaces */
        PaperPlaces: {
            /** Questions */
            questions: components["schemas"]["QuestionBoxes"][];
            /** Identity */
            identity: components["schemas"]["RegionBox"][];
            /** Identity Known */
            identity_known: boolean;
        };
        /** QuestionBoxes */
        QuestionBoxes: {
            /** Question Id */
            question_id: string;
            /** Boxes */
            boxes: components["schemas"]["RegionBox"][];
        };
        /**
         * PaperBoxes
         * @description Where one paper's answers are, when the outline alone does not say it.
         */
        PaperBoxes: {
            /**
             * Unchecked
             * @description GraderCraft thinks this is the student's own paper and nobody confirmed it.
             */
            unchecked: boolean;
            /** Own Paper */
            own_paper: boolean;
            /**
             * No Name
             * @description A person said that no name is written on the pages.
             */
            no_name: boolean;
            name_box: components["schemas"]["RegionBox"] | null;
            id_box: components["schemas"]["RegionBox"] | null;
            /**
             * Questions
             * @description Every question of the paper; without boxes when none is drawn on this paper.
             */
            questions: components["schemas"]["QuestionBoxes"][];
            /** Revision */
            revision: string;
        };
        /** PaperBoxesUpdate */
        PaperBoxesUpdate: {
            /** Revision */
            revision: string;
            /** Own Paper */
            own_paper: boolean;
            /**
             * No Name
             * @default false
             */
            no_name: boolean;
            name_box?: components["schemas"]["RegionBox"] | null;
            id_box?: components["schemas"]["RegionBox"] | null;
            /**
             * Questions
             * @default []
             */
            questions: components["schemas"]["QuestionBoxes"][];
        };
        /** LateUpdate */
        LateUpdate: {
            /** Late */
            late: boolean;
        };
        /** QAPlacedImage */
        QAPlacedImage: {
            /** Src */
            src: string;
            /**
             * Alt
             * @default
             */
            alt: string;
            /**
             * Width
             * @default 60
             */
            width: number;
            /**
             * Place
             * @description The side of the instructions the picture is printed on.
             * @default below
             * @enum {string}
             */
            place: "above" | "below" | "left" | "right";
        };
        /** UploadedFormulaSheet */
        UploadedFormulaSheet: {
            /** Src */
            src: string;
            /** Url */
            url: string;
            /** Pages */
            pages: number;
        };
        /** FolderDownloadRequest */
        FolderDownloadRequest: {
            /**
             * Path
             * @description A typed folder to save into. Left out, the folder window is shown.
             */
            path?: string;
            /**
             * Include Pdf
             * @description Whether to put the blank assignment PDF in.
             * @default true
             */
            include_pdf: boolean;
        };
        /** FolderDownloadModel */
        FolderDownloadModel: {
            /**
             * Path
             * @description The new folder; null when the window was closed without choosing.
             */
            path: string | null;
            /**
             * Name
             * @description The new folder as shown to the person, such as Documents/Quiz 3.
             */
            name: string;
            /**
             * Problems
             * @description One sentence for each file that could not be included.
             */
            problems: string[];
        };
        /** FolderImportRequest */
        FolderImportRequest: {
            /** Path */
            path: string;
        };
        /** NewAssignmentFolder */
        NewAssignmentFolder: {
            /** Name */
            name: string;
            /** Path */
            path: string;
            /** Title */
            title: string;
            /** Made */
            made: string;
            /** Has Key */
            has_key: boolean;
        };
        /** NewAssignmentFolders */
        NewAssignmentFolders: {
            /** Folders */
            folders: components["schemas"]["NewAssignmentFolder"][];
            /** Assistant Fenced */
            assistant_fenced: boolean;
            /** Prompt */
            prompt: string;
        };
        /** NewAssignmentReview */
        NewAssignmentReview: {
            /** Title */
            title: string;
            /** Qa Markdown */
            qa_markdown: string | null;
            /** Errors */
            errors: string[];
            /** Warnings */
            warnings: string[];
            /** Questions */
            questions: number;
            /** Total Points */
            total_points: number;
        };
        /** UnlistedCourse */
        UnlistedCourse: {
            /** Name */
            name: string;
            /** Bytes */
            bytes: number;
        };
        /** CoursesFolder */
        CoursesFolder: {
            /** Folder */
            folder: string;
            /** Exists */
            exists: boolean;
            /** Courses */
            courses: number;
            /** Courses Bytes */
            courses_bytes: number;
            /** Elsewhere */
            elsewhere: number;
            /** Unlisted */
            unlisted: components["schemas"]["UnlistedCourse"][];
        };
    };
    responses: never;
    parameters: never;
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
    auth_status_auth_me_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuthStatus"];
                };
            };
        };
    };
    logout_auth_logout_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    password_sign_in_auth_login_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["PasswordSignIn"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SignedIn"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    accept_invite_auth_invite_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AcceptInvite"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SignedIn"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    owner_link_auth_owner_get: {
        parameters: {
            query: {
                code: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Go on to /; sets the owner cookie when the code was taken. */
            303: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    create_invite_api_invites_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["InviteRequest"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Invite"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    staff_api_staff_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Staff"];
                };
            };
        };
    };
    add_staff_api_staff_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StaffMember"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Staff"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    change_staff_role_api_staff_role_put: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StaffMember"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Staff"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    remove_staff_api_staff_remove_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StaffEmail"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Staff"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    get_workspace_api_workspace_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkspaceInfo"];
                };
            };
        };
    };
    assignments_api_assignments_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Assignment"][];
                };
            };
        };
    };
    create_assignment_api_assignments_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AssignmentInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Assignment"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    assignment_summaries_api_assignment_summaries_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentSummary"][];
                };
            };
        };
    };
    preview_api_drafts_preview_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AssignmentInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["QAPreview"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    edit_preview_api_drafts_edit_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["VisualEditInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["VisualEditResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    balance_draft_points_api_drafts_balance_points_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["BalancePointsInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BalancePointsResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    preview_pdf_api_drafts_pdf_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AssignmentPDFInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/pdf": Blob;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    preview_layout_api_drafts_layout_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AssignmentPDFInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentLayout"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    update_assignment_api_assignments__assignment_id__put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AssignmentUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentSaved"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    delete_assignment_api_assignments__assignment_id__delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    save_rubric_api_assignments__assignment_id__questions__question_id__rubric_put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                question_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RubricEdit"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RubricEditResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    answer_fields_of_api_assignments__assignment_id__answer_fields_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AnswerFieldInfo"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    key_check_api_assignments__assignment_id__key_check_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["KeyCheckResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    source_api_assignments__assignment_id__source_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentInput"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    qa_api_assignments__assignment_id__qa_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["QAPreview"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    pdf_api_assignments__assignment_id__pdf_get: {
        parameters: {
            query?: {
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    blank_pdf_api_assignments__assignment_id__blank_pdf_get: {
        parameters: {
            query?: {
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/pdf": Blob;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    submissions_api_assignments__assignment_id__submissions_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Submission"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    statistics_api_assignments__assignment_id__statistics_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentVersionStatistics"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    questions_api_assignments__assignment_id__submissions__submission_id__questions_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Question"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    answers_api_assignments__assignment_id__submissions__submission_id__answers_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Answer"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    document_api_assignments__assignment_id__submissions__submission_id__document_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    answer_api_assignments__assignment_id__submissions__submission_id__answers__question_id__get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
                question_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Answer"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    save_api_assignments__assignment_id__submissions__submission_id__answers__question_id__put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
                question_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["GradeEdit"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GradeSaveResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    me_api_me_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Viewer"];
                };
            };
        };
    };
    list_change_requests_api_assignments__assignment_id__change_requests_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ChangeRequest"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    decide_change_request_api_assignments__assignment_id__change_requests__request_id___decision__post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                request_id: number;
                decision: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ChangeRequest"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    list_student_suggestions: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StudentSuggestion"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    decide_student_suggestion: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                suggestion_id: number;
                decision: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StudentSuggestion"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    suggest_student: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StudentSuggestionCreate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StudentSuggestion"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    save_agent_grades_api_assignments__assignment_id__agent_grades_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AgentGrades"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AgentGradesResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    replace_assignment_key_api_assignments__assignment_id__answer_key_put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AnswerKeyReplace"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AnswerKeyReplaced"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    assistant_overview_api_assignments__assignment_id__assistant_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantOverview"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    leftovers_api_assignments__assignment_id__assistant_leftovers_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantLeftovers"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    make_copy_api_assignments__assignment_id__assistant_copies_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["MakeCopy"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantCopy"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    delete_all_copies_api_assignments__assignment_id__assistant_copies_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantCopiesDeleted"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    delete_copy_api_assignments__assignment_id__assistant_copies__name__delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    preview_merge_api_assignments__assignment_id__assistant_copies__name__merge_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantLines"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    merge_copy_api_assignments__assignment_id__assistant_copies__name__merge_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantLines"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    copy_suggestions_api_assignments__assignment_id__assistant_copies__name__suggestions_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantSuggestion"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    accept_fix_api_assignments__assignment_id__assistant_copies__name__suggestions__suggestion_id__accept_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                name: string;
                suggestion_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AcceptFix"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantLines"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    dismiss_fix_api_assignments__assignment_id__assistant_copies__name__suggestions__suggestion_id__dismiss_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                name: string;
                suggestion_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantLines"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    make_key_folder_api_assignments__assignment_id__assistant_key_folders_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["MakeKeyFolder"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantKeyFolder"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    use_key_folder_api_assignments__assignment_id__assistant_key_folders_use_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UseKey"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantLines"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    asset_api_assets__name__get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    job_status_api_jobs_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FeedbackJob"][];
                };
            };
        };
    };
    feedback_api_assignments__assignment_id__submissions__submission_id__feedback_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    feedback_archive_api_assignments__assignment_id__feedback_get: {
        parameters: {
            query: {
                submission: number[];
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    retry_api_jobs__assignment_id___submission_id__retry_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    events_api_events_get: {
        parameters: {
            query?: {
                after?: number;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    get_scan_setup_api_assignments__assignment_id__scan_setup_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanSetup"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    patch_scan_setup_api_assignments__assignment_id__scan_setup_patch: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ScanSetupUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanSetup"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    list_scans_api_assignments__assignment_id__scans_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanList"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    upload_scan_api_assignments__assignment_id__scans_post: {
        parameters: {
            query: {
                filename: string;
                student_id?: string | null;
                assignment_version?: string | null;
                /** @description The PDF is one student's whole paper, never split. */
                whole_paper?: boolean;
                /** @description The paper was turned in late; one paper, instructors only. */
                late?: boolean;
                /** @description Add the paper although the student already has a submission; instructors only. */
                allow_duplicate?: boolean;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/pdf": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanBatch"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    analyze_scan_api_assignments__assignment_id__scans__batch_id__analyze_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AnalyzeScan"];
            };
        };
        responses: {
            /** @description Successful Response */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanBatch"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    review_scan_api_assignments__assignment_id__scans__batch_id__groups_put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ReviewScan"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanBatch"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    process_scan_api_assignments__assignment_id__scans__batch_id__process_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ProcessScan"];
            };
        };
        responses: {
            /** @description Successful Response */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanBatch"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    scan_pdf_api_assignments__assignment_id__scans__batch_id__pdf_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    remove_scan_api_assignments__assignment_id__scans__batch_id__remove_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ScanRevision"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanBatch"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    delete_scan_api_assignments__assignment_id__scans__batch_id__delete: {
        parameters: {
            query: {
                expected_revision: number;
            };
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    restore_scan_api_assignments__assignment_id__scans__batch_id__restore_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ScanRevision"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanBatch"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    scan_page_api_assignments__assignment_id__scans__batch_id__pages__page_number__get: {
        parameters: {
            query?: {
                size?: "small" | "large";
            };
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
                page_number: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    arrange_scan_api_assignments__assignment_id__scans__batch_id__arrange_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ArrangeScan"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanBatch"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    undo_arrangement_api_assignments__assignment_id__scans__batch_id__arrange_undo_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                batch_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ScanRevision"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ScanBatch"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    removal_api_assignments__assignment_id__submissions__submission_id__removal_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RemovalInfo"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    remove_api_assignments__assignment_id__submissions__submission_id__remove_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RemovedInfo"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    removed_api_assignments__assignment_id__removed_submissions_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RemovedInfo"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    restore_api_assignments__assignment_id__removed_submissions__submission_id__restore_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RemovedInfo"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    create_from_template_api_assignments_from_template_post: {
        parameters: {
            query: {
                title: string;
                filename: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/pdf": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Assignment"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    create_from_folder_key_api_assignments_from_folder_key_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FolderFileRequest"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FolderKeyAssignment"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    get_outline_api_assignments__assignment_id__outline_get: {
        parameters: {
            query?: {
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    save_outline_api_assignments__assignment_id__outline_put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["OutlineUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    retry_recut_api_assignments__assignment_id__outline_recut_post: {
        parameters: {
            query?: {
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    find_areas_api_assignments__assignment_id__outline_find_areas_post: {
        parameters: {
            query?: {
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    decide_area_check_api_assignments__assignment_id__outline_area_check_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AreaDecision"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    get_template_api_assignments__assignment_id__template_get: {
        parameters: {
            query?: {
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/pdf": Blob;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    replace_template_api_assignments__assignment_id__template_put: {
        parameters: {
            query: {
                filename: string;
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/pdf": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    get_overlay_api_assignments__assignment_id__outline_overlay_get: {
        parameters: {
            query: {
                page: number;
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "image/png": Blob;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    generate_template_api_assignments__assignment_id__template_generate_post: {
        parameters: {
            query?: {
                version?: string | null;
                style?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    create_version_api_assignments__assignment_id__versions_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["NewVersion"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    delete_version_api_assignments__assignment_id__versions__version__delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                version: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentOutline"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    duplicate_api_assignments__assignment_id__duplicate_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["DuplicateAssignment"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Assignment"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    list_styles_api_assignment_styles_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentStyleInfo"][];
                };
            };
        };
    };
    create_style_api_assignment_styles_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["NewAssignmentStyle"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentStyleInfo"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    upload_page_api_assignment_styles_pages_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/pdf": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StylePage"];
                };
            };
        };
    };
    starter_header_api_assignment_styles_starter_header_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BuiltHeaderModel"];
                };
            };
        };
    };
    preview_style_api_assignment_styles_preview_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StylePreview"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/pdf": Blob;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    update_style_api_assignment_styles__style_id__put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                style_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AssignmentStyleUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentStyleInfo"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    delete_style_api_assignment_styles__style_id__delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                style_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    export_style_api_assignment_styles__style_id__export_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                style_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": Blob;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    import_style_api_assignment_styles_import_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssignmentStyleInfo"];
                };
            };
        };
    };
    get_checks_api_course_checks_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CourseChecks"];
                };
            };
        };
    };
    patch_checks_api_course_checks_patch: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CourseChecksUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CourseChecks"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    get_points_api_course_points_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CoursePoints"];
                };
            };
        };
    };
    patch_points_api_course_points_patch: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CoursePointsUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CoursePoints"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    get_assignments_api_assignments__assignment_id__question_assignments_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["QuestionAssignments"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    put_assignments_api_assignments__assignment_id__question_assignments_put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["QuestionAssignmentsUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["QuestionAssignments"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    needs_look_api_assignments__assignment_id__needs_look_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["NeedsLook"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    hand_back_check_api_assignments__assignment_id__hand_back_check_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HandBackCheck"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    list_requests_api_assignments__assignment_id__regrade_requests_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RegradeRequest"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    record_api_assignments__assignment_id__submissions__submission_id__answers__question_id__regrade_requests_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
                question_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RegradeRecord"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RegradeRequest"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    resolve_api_assignments__assignment_id__regrade_requests__request_id__resolve_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                request_id: number;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RegradeClose"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RegradeRequest"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    deny_api_assignments__assignment_id__regrade_requests__request_id__deny_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                request_id: number;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RegradeClose"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RegradeRequest"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    upload_image_api_question_images_post: {
        parameters: {
            query: {
                filename: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/octet-stream": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["UploadedImage"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    preview_answer_import_api_assignments__assignment_id__answer_import_preview_post: {
        parameters: {
            query: {
                filename: string;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/octet-stream": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ImportReview"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    handwritten_key_folder_api_assignments__assignment_id__answer_import_handwritten_key_folder_post: {
        parameters: {
            query: {
                filename: string;
                confirm_unfenced?: boolean;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/octet-stream": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AssistantKeyFolder"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    key_folder_preview_api_assignments__assignment_id__answer_import_key_folders__name__preview_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ImportReview"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    list_students_api_roster_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Student"][];
                };
            };
        };
    };
    add_student_api_roster_students_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StudentDetails"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Student"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    edit_student_api_roster_students__student_id__put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                student_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StudentEdit"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StudentChange"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    remove_student_api_roster_students__student_id__delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                student_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    preview_import_api_roster_import_preview_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "text/csv": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RosterImport"];
                };
            };
        };
    };
    import_roster_api_roster_import_post: {
        parameters: {
            query: {
                expected: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "text/csv": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RosterImport"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    rubric_plan_api_assignments__assignment_id__questions__question_id__rubric_draft_plan_get: {
        parameters: {
            query?: {
                version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
                question_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DraftPlan"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    make_rubric_draft_api_assignments__assignment_id__questions__question_id__rubric_draft_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                question_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["RubricDraftInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RubricDraftResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    draft_job_api_assignments__assignment_id__ai_drafts_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DraftJob"] | null;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    start_drafts_api_assignments__assignment_id__ai_drafts_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DraftJob"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    dismiss_drafts_api_assignments__assignment_id__ai_drafts_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    draft_plan_api_assignments__assignment_id__ai_drafts_plan_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DraftPlan"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    cancel_drafts_api_assignments__assignment_id__ai_drafts_cancel_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    confirm_draft_api_assignments__assignment_id__submissions__submission_id__answers__question_id__ai_review_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
                question_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AIReview"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GradeSaveResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    read_job_api_assignments__assignment_id__read_answers_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ReadJob"] | null;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    start_reading_api_assignments__assignment_id__read_answers_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ReadAnswersInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ReadJob"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    dismiss_reading_api_assignments__assignment_id__read_answers_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    read_plan_api_assignments__assignment_id__read_answers_plan_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ReadPlan"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    cancel_reading_api_assignments__assignment_id__read_answers_cancel_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_grades_api_assignments__assignment_id__canvas_grades_get: {
        parameters: {
            query?: {
                partial?: boolean;
                course_id?: number | null;
                canvas_assignment_id?: number | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasGradesPreview"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_gradebook_columns_api_assignments__assignment_id__canvas_gradebook_columns_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "text/csv": string;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GradebookColumnInfo"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_gradebook_api_assignments__assignment_id__canvas_gradebook_post: {
        parameters: {
            query: {
                column: string;
                partial?: boolean;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "text/csv": string;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GradebookResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_status_api_canvas_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasStatus"];
                };
            };
        };
    };
    canvas_connect_api_canvas_put: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CanvasConnect"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasConnected"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_disconnect_api_canvas_delete: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    canvas_courses_api_canvas_courses_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasCourseInfo"][];
                };
            };
        };
    };
    canvas_assignments_api_canvas_courses__course_id__assignments_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                course_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasAssignmentInfo"][];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_post_job_api_assignments__assignment_id__canvas_post_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasPostJob"] | null;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_post_api_assignments__assignment_id__canvas_post_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CanvasPostInput"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasPostJob"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_post_cancel_api_assignments__assignment_id__canvas_post_cancel_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_import_job_api_assignments__assignment_id__canvas_import_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasImportJob"] | null;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_import_api_assignments__assignment_id__canvas_import_post: {
        parameters: {
            query?: {
                assignment_version?: string | null;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/zip": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanvasImportJob"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    canvas_import_dismiss_api_assignments__assignment_id__canvas_import_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    setup_health_api_setup_health_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HealthReport"];
                };
            };
        };
    };
    setup_ai_api_setup_ai_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AISetup"];
                };
            };
        };
    };
    choose_provider_api_setup_ai_provider_put: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["ChooseProvider"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AISetup"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    choose_handwriting_api_setup_ai_handwriting_put: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["HandwritingChoice"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AISetup"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    withdraw_consent_api_setup_ai_consent_delete: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    add_service_api_setup_ai_services_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["AddService"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TestResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    test_provider_api_setup_ai_providers__name__test_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["TestProvider"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TestResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    forget_key_api_setup_ai_providers__name__key_delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    remove_provider_api_setup_ai_providers__name__delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    set_student_api_assignments__assignment_id__submissions__submission_id__student_put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["StudentUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Submission"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    set_late_api_assignments__assignment_id__submissions__submission_id__late_put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["LateUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Submission"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    paper_places_api_assignments__assignment_id__submissions__submission_id__places_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaperPlaces"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    paper_boxes_api_assignments__assignment_id__submissions__submission_id__boxes_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaperBoxes"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    save_paper_boxes_api_assignments__assignment_id__submissions__submission_id__boxes_put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["PaperBoxesUpdate"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaperBoxes"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    submission_pdf_api_assignments__assignment_id__submissions__submission_id__pdf_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
                submission_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/pdf": Blob;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    match_roster_api_assignments__assignment_id__submissions_match_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RosterMatches"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    info_api_server_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ServerInfo"];
                };
            };
        };
    };
    key_proof_api_server_proof_get: {
        parameters: {
            query: {
                nonce: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["KeyProof"];
                };
            };
        };
    };
    quit_server_api_server_quit_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    list_workspaces_api_workspaces_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkspaceSummary"][];
                };
            };
        };
    };
    create_workspace_api_workspaces_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["NewCourse"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkspaceSummary"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    update_workspace_api_workspaces__workspace_id__put: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CourseForm"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkspaceSummary"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    remove_workspace_api_workspaces__workspace_id__delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    delete_workspace_api_workspaces__workspace_id__delete_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["DeleteCourse"];
            };
        };
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    last_update_check_api_help_update_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["UpdateCheck"] | null;
                };
            };
        };
    };
    check_for_update_api_help_update_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["UpdateCheck"];
                };
            };
        };
    };
    update_install_state_api_help_update_install_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["UpdateInstall"];
                };
            };
        };
    };
    install_update_api_help_update_install_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["UpdateInstall"];
                };
            };
        };
    };
    computer_health_api_help_health_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HealthReport"];
                };
            };
        };
    };
    courses_folder_api_help_courses_folder_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CoursesFolder"];
                };
            };
        };
    };
    show_courses_folder_api_help_courses_folder_show_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
        };
    };
    computer_api_help_computer_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ComputerDetails"];
                };
            };
        };
    };
    storage_api_help_courses__workspace_id__storage_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CourseStorageDetails"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    show_folder_api_help_courses__workspace_id__show_folder_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    save_copy_api_workspaces__workspace_id__copies_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SaveCopy"];
            };
        };
        responses: {
            /** @description Successful Response */
            202: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CopyJob"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    copy_status_api_course_copies__job_id__get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                job_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CopyJob"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    copy_file_api_course_copies__job_id__file_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                job_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/octet-stream": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    upload_copy_api_course_copies_uploads_post: {
        parameters: {
            query: {
                filename: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/octet-stream": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["UploadedCopy"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    open_copy_api_course_copies_uploads__upload_id__open_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                upload_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["OpenCopy"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkspaceSummary"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    next_term_api_workspaces__workspace_id__next_term_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["NextTermCourse"];
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkspaceSummary"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    freed_space_api_workspaces__workspace_id__freed_space_get: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FreedSpace"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    browse_api_folder_intake_browse_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["BrowseRequest"] | null;
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ChosenFolder"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    scan_api_folder_intake_scan_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FolderRequest"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FolderContentsModel"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    folder_file_api_folder_intake_file_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FolderFileRequest"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/octet-stream": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    course_storage_api_course_storage_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CourseStorage"];
                };
            };
        };
    };
    set_course_storage_api_course_storage_put: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SetCourseStorage"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CourseStorage"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    check_folder_api_course_storage_check_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FolderCheckRequest"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FolderCheckResult"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    suggest_api_course_storage_suggest_post: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SuggestRequest"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SuggestedFolder"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    move_course_api_workspaces__workspace_id__move_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                workspace_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["MoveCourse"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CourseStorage"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    upload_formula_sheet_api_formula_sheets_post: {
        parameters: {
            query: {
                filename: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/octet-stream": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["UploadedFormulaSheet"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    save_assignment_folder_api_assignments__assignment_id__folder_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FolderDownloadRequest"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["FolderDownloadModel"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    download_assignment_zip_api_assignments__assignment_id__folder_zip_get: {
        parameters: {
            query?: {
                /** @description Whether to put the blank assignment PDF in. */
                include_pdf?: boolean;
            };
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/zip": unknown;
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    preview_folder_answer_import_api_assignments__assignment_id__answer_import_folder_preview_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                assignment_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["FolderImportRequest"];
            };
        };
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ImportReview"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    new_assignment_folders_api_assistant_new_assignments_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["NewAssignmentFolders"];
                };
            };
        };
    };
    make_new_assignment_folder_api_assistant_new_assignments_post: {
        parameters: {
            query: {
                filename: string;
                confirm_unfenced?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/pdf": Blob;
            };
        };
        responses: {
            /** @description Successful Response */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["NewAssignmentFolder"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    delete_new_assignment_folder_api_assistant_new_assignments__name__delete: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
    review_new_assignment_api_assistant_new_assignments__name__review_post: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                name: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Successful Response */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["NewAssignmentReview"];
                };
            };
            /** @description Validation Error */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["HTTPValidationError"];
                };
            };
        };
    };
}
