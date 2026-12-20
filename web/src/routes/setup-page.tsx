import { useState, type FormEvent } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  CircleAlert,
  CircleCheck,
  CircleX,
  ExternalLink,
  RefreshCw,
} from 'lucide-react';
import {
  addService,
  aiSetupQuery,
  chooseHandwriting,
  chooseProvider,
  forgetKey,
  healthQuery,
  removeProvider,
  testProvider,
  withdrawConsent,
  type AISetup,
  type ConsentInfo,
  type HealthCheck,
  type ProviderInfo,
  type TestResult,
} from '@/api/setup';
import { ErrorAlert } from '@/components/error-alert';
import { PageHeading } from '@/components/page-heading';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { errorMessage } from '@/lib/error-message';

const selectClass =
  'h-8 w-full min-w-0 rounded-md border border-input bg-transparent px-2 text-sm disabled:opacity-50';

function Consent({
  consent,
  onAccept,
  onCancel,
}: {
  consent: ConsentInfo;
  onAccept?: () => void;
  onCancel?: () => void;
}) {
  return (
    <div className="grid gap-2 rounded-md border p-3 text-sm">
      <p className="font-medium">{consent.title}</p>
      {consent.paragraphs.map((paragraph) => (
        <p key={paragraph} className="text-muted-foreground">
          {paragraph}
        </p>
      ))}
      {consent.leaves_machine.length > 0 && (
        <>
          <p>What leaves this computer:</p>
          <ul className="list-disc pl-5 text-muted-foreground">
            {consent.leaves_machine.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </>
      )}
      {onAccept && (
        <div className="flex flex-wrap gap-2">
          {/* Sending student work to a cloud service: allowed, worth a second look. */}
          <Button variant="warning" onClick={onAccept}>
            {consent.accept_label}
          </Button>
          {onCancel && (
            <Button variant="outline" onClick={onCancel}>
              Cancel
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

function Result({ result }: { result: TestResult | string }) {
  const failed = typeof result === 'string' || !result.ok;
  const lines = typeof result === 'string' ? [result] : result.lines;
  return (
    <div
      role={failed ? 'alert' : 'status'}
      className={`grid gap-1 text-sm ${failed ? 'text-destructive' : ''}`}
    >
      {lines.map((line) => (
        <p key={line} className="wrap-anywhere">
          {line}
        </p>
      ))}
    </div>
  );
}

/** One provider row: use it, test it, forget its key or remove it. */
function ProviderRow({
  provider,
  canConfigure,
  onChanged,
}: {
  provider: ProviderInfo;
  canConfigure: boolean;
  onChanged: (setup?: AISetup) => void;
}) {
  const [armed, setArmed] = useState<
    'use' | 'test' | 'forget' | 'remove' | null
  >(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<TestResult | string | null>(null);

  async function run(action: () => Promise<TestResult | string | void>) {
    setBusy(true);
    setResult(null);
    try {
      const outcome = await action();
      if (outcome) setResult(outcome);
    } catch (caught) {
      setResult(errorMessage(caught));
    } finally {
      setArmed(null);
      setBusy(false);
    }
  }

  const use = (accept: boolean) =>
    run(async () => onChanged(await chooseProvider(provider.name, accept)));
  const test = (confirm: boolean) =>
    run(() => testProvider(provider.name, confirm));

  return (
    <li className="grid gap-2 border-b py-3 last:border-b-0">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="font-medium">
            {provider.label}
            {provider.in_use && (
              <span className="ml-2 rounded bg-muted px-1.5 py-0.5 text-xs">
                In use
              </span>
            )}
          </p>
          <p className="text-sm wrap-anywhere text-muted-foreground">
            {provider.cloud ? provider.host : 'On this computer'} ·{' '}
            {provider.status}
          </p>
        </div>
        {canConfigure && (
          <div className="flex flex-wrap gap-2">
            {!provider.in_use && (
              <Button
                size="sm"
                disabled={busy}
                onClick={() =>
                  provider.consent ? setArmed('use') : void use(false)
                }
              >
                Use
              </Button>
            )}
            <Button
              size="sm"
              variant="outline"
              disabled={busy}
              onClick={() =>
                provider.cloud ? setArmed('test') : void test(false)
              }
            >
              {busy ? 'Working…' : 'Test'}
            </Button>
            {provider.key_source === 'keystore' && (
              <Button
                size="sm"
                variant="outline"
                disabled={busy}
                onClick={() => setArmed('forget')}
              >
                Forget key
              </Button>
            )}
            {provider.removable && (
              <Button
                size="sm"
                variant="outline"
                disabled={busy}
                onClick={() => setArmed('remove')}
              >
                Remove
              </Button>
            )}
          </div>
        )}
      </div>
      {armed === 'use' && provider.consent && (
        <Consent
          consent={provider.consent}
          onAccept={() => void use(true)}
          onCancel={() => setArmed(null)}
        />
      )}
      {armed === 'test' && (
        <Confirm
          text={`Testing sends one short prompt, with no student data in it, to ${provider.host}.`}
          action="Send the test"
          onConfirm={() => void test(true)}
          onCancel={() => setArmed(null)}
        />
      )}
      {armed === 'forget' && (
        <Confirm
          text={`Delete ${provider.label}'s key from this computer's password store? The key keeps working until you revoke it on the service's website.`}
          action="Forget key"
          onConfirm={() =>
            void run(async () => {
              await forgetKey(provider.name);
              onChanged();
              return 'Key removed.';
            })
          }
          onCancel={() => setArmed(null)}
        />
      )}
      {armed === 'remove' && (
        <Confirm
          text={`Remove ${provider.label} and its saved key from this computer?`}
          action="Remove"
          onConfirm={() =>
            void run(async () => {
              await removeProvider(provider.name);
              onChanged();
            })
          }
          onCancel={() => setArmed(null)}
        />
      )}
      {result && <Result result={result} />}
    </li>
  );
}

function Confirm({
  text,
  action,
  onConfirm,
  onCancel,
}: {
  text: string;
  action: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  return (
    <div className="grid gap-2 rounded-md border p-3 text-sm">
      <p>{text}</p>
      <div className="flex gap-2">
        <Button size="sm" onClick={onConfirm}>
          {action}
        </Button>
        <Button size="sm" variant="outline" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </div>
  );
}

function AddService({
  setup,
  onChanged,
}: {
  setup: AISetup;
  onChanged: () => void;
}) {
  const [name, setName] = useState('');
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<TestResult | string | null>(null);
  const service = setup.services.find((item) => item.name === name);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!service) return;
    setBusy(true);
    setResult(null);
    const pasted = key;
    // The key stays in this page no longer than it takes to send it.
    setKey('');
    try {
      setResult(await addService(service.name, pasted));
      onChanged();
    } catch (caught) {
      setResult(errorMessage(caught));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="grid gap-3" onSubmit={(event) => void submit(event)}>
      <div className="grid gap-1.5">
        <Label htmlFor="setup-service">Service</Label>
        <select
          id="setup-service"
          className={selectClass}
          value={name}
          onChange={(event) => {
            setName(event.target.value);
            setResult(null);
          }}
        >
          <option value="">Choose a service</option>
          {setup.services.map((item) => (
            <option key={item.name} value={item.name}>
              {item.label}
              {item.installed ? ' (added)' : ''}
            </option>
          ))}
        </select>
      </div>
      {service && (
        <div className="grid gap-2 text-sm">
          {service.summary && (
            <p className="text-muted-foreground">{service.summary}</p>
          )}
          {service.unavailable ? (
            <p className="text-destructive">{service.unavailable}</p>
          ) : service.needs_key ? (
            <>
              {service.key_url && (
                <a
                  href={service.key_url}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center gap-1 underline underline-offset-4"
                >
                  Create a key on the service's website
                  <ExternalLink className="size-3.5" aria-hidden="true" />
                </a>
              )}
              <div className="grid gap-1.5">
                <Label htmlFor="setup-key">
                  Key
                  {service.installed
                    ? ' (leave empty to keep the saved one)'
                    : ''}
                </Label>
                <Input
                  id="setup-key"
                  type="password"
                  autoComplete="off"
                  value={key}
                  onChange={(event) => setKey(event.target.value)}
                />
              </div>
              <p className="text-muted-foreground">
                Kept in {setup.keystore_name}, never in a file. Adding it tests
                the service with one short prompt that holds no student data;
                student work is sent only after you choose it and agree.
              </p>
            </>
          ) : (
            <p className="text-muted-foreground">{service.setup_hint}</p>
          )}
        </div>
      )}
      {!setup.keystore_available && (
        <p className="text-sm text-destructive">{setup.keystore_reason}</p>
      )}
      <div>
        <Button
          type="submit"
          disabled={
            busy ||
            !service ||
            Boolean(service.unavailable) ||
            (service.needs_key && !service.installed && !key.trim())
          }
        >
          {busy ? 'Adding and testing…' : 'Add and test'}
        </Button>
      </div>
      {result && <Result result={result} />}
    </form>
  );
}

function StatusIcon({ status }: { status: HealthCheck['status'] }) {
  if (status === 'ready')
    return (
      <CircleCheck
        className="size-4 shrink-0 text-emerald-600"
        aria-label="Ready"
      />
    );
  if (status === 'broken')
    return (
      <CircleX
        className="size-4 shrink-0 text-destructive"
        aria-label="Broken"
      />
    );
  return (
    <CircleAlert
      className="size-4 shrink-0 text-amber-600"
      aria-label="Needs attention"
    />
  );
}

function Health() {
  const health = useQuery(healthQuery);
  return (
    <section className="grid gap-3" aria-labelledby="setup-health">
      <div className="flex items-center justify-between gap-2">
        <h2 id="setup-health" className="text-base font-semibold">
          This computer
        </h2>
        <Button
          size="sm"
          variant="outline"
          disabled={health.isFetching}
          onClick={() => void health.refetch()}
        >
          <RefreshCw aria-hidden="true" />
          {health.isFetching ? 'Checking…' : 'Check again'}
        </Button>
      </div>
      <p className="text-sm text-muted-foreground">
        Everything needed to grade comes with GraderCraft. Only a row that is
        not ready asks you to do something.
      </p>
      {health.error && (
        <ErrorAlert title="The checks could not run." error={health.error} />
      )}
      {!health.data && !health.error && (
        <p className="text-sm text-muted-foreground">Checking this computer…</p>
      )}
      {health.data && (
        <ul className="grid gap-0 rounded-md border">
          {health.data.checks.map((check) => (
            <li
              key={check.name}
              className="grid gap-1 border-b p-3 text-sm last:border-b-0"
            >
              <div className="flex items-center gap-2">
                <StatusIcon status={check.status} />
                <span className="font-medium">{check.name}</span>
              </div>
              <p className="wrap-anywhere text-muted-foreground">
                {check.detail}
              </p>
              {check.status !== 'ready' && check.impact && (
                <p className="wrap-anywhere">{check.impact}</p>
              )}
              {check.status !== 'ready' && check.fix && (
                <pre className="overflow-x-auto rounded bg-muted p-2 text-xs whitespace-pre-wrap">
                  {check.fix}
                </pre>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

const handwritingChoices = [
  {
    title: 'Your AI assistant',
    line: 'Uses your own subscription and you run it, one copy at a time. A copy with names and IDs painted out leaves this computer only to the assistant you choose. Nothing to set up here.',
  },
  {
    title: 'Built-in AI with an API key',
    line: 'Pay per use, fastest, one click. Cropped answers with names and IDs painted out go to the provider you choose.',
  },
  {
    title: 'A local model',
    line: 'Free and private: nothing leaves this computer. Weaker for handwriting.',
  },
];

/** The three ways to read and grade handwriting, in the order we recommend. */
function HandwritingAi({
  setup,
  onChanged,
}: {
  setup: AISetup;
  onChanged: (setup: AISetup) => void;
}) {
  const [error, setError] = useState('');
  const kind = setup.handwriting_ai_kind;
  async function choose(accepted: boolean) {
    setError('');
    try {
      onChanged(await chooseHandwriting(accepted));
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }
  return (
    <section className="grid gap-3" aria-labelledby="setup-handwriting">
      <h2 id="setup-handwriting" className="text-base font-semibold">
        AI for reading and grading
      </h2>
      <p className="text-sm text-muted-foreground">
        Handwriting is read and graded only with one of these. Without them,
        grade from the answer picture.
      </p>
      <ol className="grid list-decimal gap-2 pl-5 text-sm">
        {handwritingChoices.map((choice) => (
          <li key={choice.title}>
            <strong>{choice.title}.</strong>{' '}
            <span className="text-muted-foreground">{choice.line}</span>
          </li>
        ))}
      </ol>
      <p role="status" className="text-sm">
        {setup.handwriting_ai
          ? kind === 'local'
            ? 'Built-in AI is on: a local model, weaker for handwriting.'
            : 'Built-in AI is on: your API key.'
          : `Built-in AI is off. ${setup.handwriting_ai_reason}.`}
      </p>
      {!setup.cloud && (
        <label className="flex items-start gap-2 text-sm">
          <input
            type="checkbox"
            className="mt-1"
            disabled={!setup.can_configure}
            checked={setup.local_model_for_handwriting}
            onChange={(event) => void choose(event.target.checked)}
          />
          <span>
            Use the local model for handwriting anyway (weaker)
            <span className="block text-muted-foreground">
              Small local models read and grade handwriting poorly. Their
              readings are labelled rough and every grade needs your check.
            </span>
          </span>
        </label>
      )}
      {error && <Result result={error} />}
    </section>
  );
}

export default function SetupPage() {
  const client = useQueryClient();
  const ai = useQuery(aiSetupQuery);
  const [consentError, setConsentError] = useState('');

  function changed(setup?: AISetup) {
    if (setup) client.setQueryData(aiSetupQuery.queryKey, setup);
    // Read answers, AI drafts and the health report all depend on it.
    void client.invalidateQueries({ queryKey: ['setup'] });
    void client.invalidateQueries({ queryKey: ['assignments'] });
  }

  async function withdraw() {
    setConsentError('');
    try {
      await withdrawConsent();
      changed();
    } catch (caught) {
      setConsentError(errorMessage(caught));
    }
  }

  async function acceptCurrent(setup: AISetup) {
    setConsentError('');
    try {
      changed(await chooseProvider(setup.provider, true));
    } catch (caught) {
      setConsentError(errorMessage(caught));
    }
  }

  const setup = ai.data;
  return (
    <>
      <PageHeading
        title="Setup"
        description="The AI GraderCraft may use, and whether this computer is ready."
      />
      <div className="grid max-w-3xl gap-10">
        {setup && <HandwritingAi setup={setup} onChanged={changed} />}
        <section className="grid gap-3" aria-labelledby="setup-ai">
          <h2 id="setup-ai" className="text-base font-semibold">
            Built-in AI
          </h2>
          {ai.error && (
            <ErrorAlert title="The AI setup could not load." error={ai.error} />
          )}
          {setup && (
            <>
              <p className="text-sm">
                Using <strong>{setup.label}</strong>{' '}
                {setup.cloud ? `at ${setup.host}` : 'on this computer'}.{' '}
                <span className="text-muted-foreground">{setup.statement}</span>
              </p>
              {!setup.can_configure && (
                <p className="text-sm text-muted-foreground">
                  Changes can only be made on the computer GraderCraft runs on.
                </p>
              )}
              {setup.problems.length > 0 && (
                <Alert>
                  <CircleAlert aria-hidden="true" />
                  <AlertTitle>The AI can't be used yet</AlertTitle>
                  <AlertDescription>
                    <ul className="list-disc pl-5">
                      {setup.problems.map((problem) => (
                        <li key={problem}>{problem}</li>
                      ))}
                    </ul>
                  </AlertDescription>
                </Alert>
              )}
              {setup.consent && (
                <Consent
                  consent={setup.consent}
                  onAccept={
                    setup.can_configure
                      ? () => void acceptCurrent(setup)
                      : undefined
                  }
                />
              )}
              {consentError && <Result result={consentError} />}
              {setup.consent_given && setup.can_configure && (
                <p className="text-sm text-muted-foreground">
                  You agreed to send student work to {setup.host}.{' '}
                  <button
                    type="button"
                    className="underline underline-offset-4"
                    onClick={() => void withdraw()}
                  >
                    Withdraw consent
                  </button>
                </p>
              )}
              <ul className="rounded-md border px-3">
                {setup.providers.map((provider) => (
                  <ProviderRow
                    key={provider.name}
                    provider={provider}
                    canConfigure={setup.can_configure}
                    onChanged={changed}
                  />
                ))}
              </ul>
              {setup.can_configure && (
                <div className="grid gap-3">
                  <h3 className="text-sm font-semibold">Add an AI service</h3>
                  <AddService setup={setup} onChanged={() => changed()} />
                </div>
              )}
            </>
          )}
        </section>
        <Health />
      </div>
    </>
  );
}
