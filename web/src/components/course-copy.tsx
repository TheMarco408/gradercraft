import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { Download, FolderInput } from 'lucide-react';
import {
  copyFileUrl,
  copyJobQuery,
  courseCopySuffix,
  openCourseCopy,
  saveCourseCopy,
  uploadCourseCopy,
  type CopyJob,
  type UploadedCopy,
} from '@/api/course-copies';
import { serverInfoQuery } from '@/api/server';
import { ErrorAlert } from '@/components/error-alert';
import { SteadyLabel } from '@/components/steady-label';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { passphraseProblem } from '@/lib/course-copy';
import { formatBytes } from '@/lib/help-format';
import { setPreference, usePreferences } from '@/stores/preferences';

function download(jobId: string) {
  const link = document.createElement('a');
  link.href = copyFileUrl(jobId);
  link.download = '';
  document.body.append(link);
  link.click();
  link.remove();
}

function SavingCopy({
  jobId,
  onReady,
}: {
  jobId: string;
  onReady?: (job: CopyJob) => void;
}) {
  const job = useQuery(copyJobQuery(jobId));
  const started = useRef(false);
  const data = job.data;
  useEffect(() => {
    if (data?.status !== 'ready' || started.current) return;
    started.current = true;
    download(data.id);
    onReady?.(data);
  }, [data, onReady]);
  if (job.error)
    return (
      <ErrorAlert title="The copy could not be saved." error={job.error} />
    );
  if (!data || data.status === 'saving')
    return (
      <p role="status" className="text-sm text-muted-foreground">
        {data?.message ?? 'Starting…'}
      </p>
    );
  if (data.status === 'failed')
    return (
      <ErrorAlert
        title="The copy could not be saved."
        error={new Error(data.message)}
      />
    );
  return (
    <div role="status" className="grid gap-2 text-sm">
      <p>
        Saved <strong className="wrap-anywhere">{data.filename}</strong> (
        {formatBytes(data.size)}). Your browser is downloading it; keep it
        somewhere safe, like a backup drive.
      </p>
      {data.missing > 0 && (
        <p className="text-muted-foreground">
          {data.missing} {data.missing === 1 ? 'file' : 'files'} the course
          refers to were already missing and are not in the copy.
        </p>
      )}
      {data.remember_error && (
        <p className="text-destructive">{data.remember_error}</p>
      )}
      <div>
        <Button variant="outline" size="sm" onClick={() => download(data.id)}>
          <Download aria-hidden="true" />
          Download again
        </Button>
      </div>
    </div>
  );
}

/** Ask for a passphrase if copies are encrypted, save, and download. */
export function SaveCourseCopyForm({
  course,
  onReady,
  formId,
}: {
  course: { id: string; number: string };
  onReady?: (job: CopyJob) => void;
  /** The id of the form, so a dialog footer button can submit it. */
  formId: string;
}) {
  const encrypt = usePreferences((state) => state.encryptCourseCopies);
  const server = useQuery(serverInfoQuery);
  const atComputer = Boolean(server.data?.can_quit);
  const first = useId();
  const second = useId();
  const [passphrase, setPassphrase] = useState('');
  const [again, setAgain] = useState('');
  const [remember, setRemember] = useState(false);
  const [problem, setProblem] = useState<string>();
  const save = useMutation({
    mutationFn: () =>
      saveCourseCopy(
        course.id,
        encrypt ? passphrase : null,
        encrypt && atComputer && remember
      ),
  });
  function submit(event: FormEvent) {
    event.preventDefault();
    if (save.isPending || save.data) return;
    const found = encrypt ? passphraseProblem(passphrase, again) : undefined;
    setProblem(found);
    if (!found) save.mutate();
  }
  if (save.data) return <SavingCopy jobId={save.data.id} onReady={onReady} />;
  return (
    <form id={formId} className="grid gap-3" onSubmit={submit}>
      <p className="text-sm text-muted-foreground">
        One file with {course.number}’s assignments, scans, grades, comments and
        history. Open it later from the course list to get the course back.
      </p>
      {encrypt ? (
        <>
          <div className="grid gap-1.5">
            <Label htmlFor={first}>Passphrase</Label>
            <Input
              id={first}
              type="password"
              autoComplete="new-password"
              value={passphrase}
              aria-invalid={Boolean(problem)}
              onChange={(event) => setPassphrase(event.target.value)}
            />
          </div>
          <div className="grid gap-1.5">
            <Label htmlFor={second}>Passphrase again</Label>
            <Input
              id={second}
              type="password"
              autoComplete="new-password"
              value={again}
              aria-invalid={Boolean(problem)}
              onChange={(event) => setAgain(event.target.value)}
            />
          </div>
          {problem && <p className="text-sm text-destructive">{problem}</p>}
          <p className="text-sm font-medium">
            Without this passphrase nobody, including you, can open the copy.
            There is no way to recover it.
          </p>
          {atComputer && (
            <Label className="flex items-center gap-2 text-sm leading-normal font-normal">
              <Checkbox checked={remember} onCheckedChange={setRemember} />
              Remember on this computer (in the system keychain)
            </Label>
          )}
        </>
      ) : (
        <p className="text-sm text-muted-foreground">
          Encryption is turned off in Settings → Course copies: anyone with the
          file can open it.
        </p>
      )}
      {save.error && <ErrorAlert error={save.error} />}
    </form>
  );
}

export function SaveCourseCopyButton({
  course,
  className,
}: {
  course: { id: string; number: string };
  className?: string;
}) {
  const [key, setKey] = useState(0);
  const [done, setDone] = useState(false);
  const formId = useId();
  return (
    <AlertDialog
      onOpenChange={(open) => {
        if (open) {
          setKey((value) => value + 1);
          setDone(false);
        }
      }}
    >
      <AlertDialogTrigger
        render={<Button variant="outline" className={className} />}
      >
        Save a course copy…
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle className="wrap-anywhere">
            Save a copy of {course.number}
          </AlertDialogTitle>
          <AlertDialogDescription className="sr-only">
            Save the course as one file.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <SaveCourseCopyForm
          key={key}
          course={course}
          formId={formId}
          onReady={() => setDone(true)}
        />
        <AlertDialogFooter>
          <AlertDialogCancel>{done ? 'Close' : 'Cancel'}</AlertDialogCancel>
          {!done && (
            <Button type="submit" form={formId}>
              Save course copy
            </Button>
          )}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

export function EncryptCourseCopiesSetting() {
  const encrypt = usePreferences((state) => state.encryptCourseCopies);
  const id = useId();
  return (
    <div className="flex items-start gap-3">
      <Switch
        id={id}
        checked={encrypt}
        onCheckedChange={(checked) =>
          setPreference('encryptCourseCopies', checked)
        }
      />
      <div className="grid gap-0.5">
        <Label htmlFor={id}>Encrypt course copies</Label>
        <p className="text-sm text-muted-foreground">
          Recommended. A copy holds student work; encrypted, it needs your
          passphrase to open. Applies to copies saved in this browser.
        </p>
      </div>
    </div>
  );
}

/** Upload a course copy, ask for its passphrase if needed, and open it as a new course. */
export function OpenCourseCopyButton({
  className,
  variant = 'outline',
  label = 'Open a course copy…',
}: {
  className?: string;
  variant?: 'outline' | 'link';
  label?: string;
}) {
  const fileId = useId();
  const passphraseId = useId();
  const formId = useId();
  const [file, setFile] = useState<File | null>(null);
  const [percent, setPercent] = useState(0);
  const [passphrase, setPassphrase] = useState('');
  const upload = useMutation({
    mutationFn: (chosen: File) => uploadCourseCopy(chosen, setPercent),
  });
  const open = useMutation({
    mutationFn: (uploaded: UploadedCopy) =>
      openCourseCopy(
        uploaded.id,
        uploaded.locked && !uploaded.remembered ? passphrase : null
      ),
    onSuccess: (course) => window.location.assign(course.url),
  });
  const uploaded = upload.data;
  const asks = uploaded?.locked && !uploaded.remembered;
  function reset() {
    setFile(null);
    setPercent(0);
    setPassphrase('');
    upload.reset();
    open.reset();
  }
  function submit(event: FormEvent) {
    event.preventDefault();
    if (uploaded && !open.isPending && (!asks || passphrase))
      open.mutate(uploaded);
  }
  return (
    <AlertDialog
      onOpenChange={(isOpen, details) => {
        if (upload.isPending || open.isPending) return details.cancel();
        if (isOpen) reset();
      }}
    >
      <AlertDialogTrigger
        render={
          <Button type="button" variant={variant} className={className} />
        }
      >
        {variant === 'outline' && <FolderInput aria-hidden="true" />}
        {label}
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Open a course copy</AlertDialogTitle>
          <AlertDialogDescription>
            The copy becomes a new course with every assignment, grade and
            comment. It never changes a course you already have.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <form id={formId} className="grid gap-3" onSubmit={submit}>
          <div className="grid gap-1.5">
            <Label htmlFor={fileId}>Course copy file</Label>
            <p className="text-sm text-muted-foreground">
              The file that ends in <code>{courseCopySuffix}</code>, saved from
              Course settings → Course copies.
            </p>
            <input
              id={fileId}
              type="file"
              accept={courseCopySuffix}
              className="sr-only"
              disabled={upload.isPending || open.isPending}
              onChange={(event) => {
                const chosen = event.target.files?.[0] ?? null;
                event.target.value = '';
                reset();
                setFile(chosen);
                if (chosen) upload.mutate(chosen);
              }}
            />
            <div className="flex flex-wrap items-center gap-3">
              <Button
                type="button"
                variant="outline"
                disabled={upload.isPending || open.isPending}
                onClick={() => document.getElementById(fileId)?.click()}
              >
                <FolderInput aria-hidden="true" />
                {file ? 'Choose a different file…' : 'Choose the file…'}
              </Button>
              <span className="min-w-0 truncate text-sm">
                {file ? file.name : 'No file chosen'}
              </span>
            </div>
          </div>
          {upload.isPending && (
            <p role="status" className="text-sm text-muted-foreground">
              Uploading {file?.name}… {percent}%
            </p>
          )}
          {upload.error && <ErrorAlert error={upload.error} />}
          {uploaded && !uploaded.locked && (
            <p className="text-sm text-muted-foreground">
              This copy is not encrypted.
            </p>
          )}
          {uploaded?.remembered && (
            <p className="text-sm text-muted-foreground">
              This computer remembers its passphrase.
            </p>
          )}
          {asks && (
            <div className="grid gap-1.5">
              <Label htmlFor={passphraseId}>Passphrase</Label>
              <Input
                id={passphraseId}
                type="password"
                autoComplete="current-password"
                autoFocus
                value={passphrase}
                onChange={(event) => setPassphrase(event.target.value)}
              />
            </div>
          )}
          {open.error && <ErrorAlert error={open.error} />}
        </form>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={upload.isPending || open.isPending}>
            Cancel
          </AlertDialogCancel>
          <Button
            type="submit"
            form={formId}
            disabled={!uploaded || open.isPending || (asks && !passphrase)}
          >
            <SteadyLabel
              busy={open.isPending}
              idle="Open as a new course"
              working="Opening…"
            />
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
