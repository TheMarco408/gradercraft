// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import SetupPage from './setup-page';
import {
  addService,
  chooseHandwriting,
  chooseProvider,
  forgetKey,
  withdrawConsent,
  type AISetup,
} from '@/api/setup';

const consent = {
  title: 'Send student work to api.anthropic.com?',
  paragraphs: ['Anthropic is a cloud service.'],
  leaves_machine: ['Answer images'],
  accept_label: 'Send student work to api.anthropic.com',
};

const setup: AISetup = {
  provider: 'ollama',
  label: 'Ollama',
  cloud: false,
  host: 'http://localhost:11434',
  problems: ['Ollama is not running.'],
  consent: null,
  consent_given: false,
  cloud_allowed: true,
  statement: 'Student work stays on this computer.',
  providers: [
    {
      name: 'ollama',
      label: 'Ollama',
      summary: '',
      host: 'http://localhost:11434',
      cloud: false,
      status: 'not running',
      in_use: true,
      needs_key: false,
      key_source: '',
      removable: false,
      credential_command: false,
      consent: null,
    },
    {
      name: 'anthropic',
      label: 'Anthropic',
      summary: '',
      host: 'https://api.anthropic.com/v1',
      cloud: true,
      status: 'key saved',
      in_use: false,
      needs_key: true,
      key_source: 'keystore',
      removable: true,
      credential_command: false,
      consent,
    },
  ],
  services: [
    {
      name: 'openai',
      label: 'OpenAI',
      summary: 'GPT models.',
      setup_hint: '',
      host: 'https://api.openai.com/v1',
      key_url: 'https://platform.openai.com/api-keys',
      needs_key: true,
      installed: false,
      unavailable: '',
    },
  ],
  keystore_available: true,
  keystore_name: 'the macOS Keychain',
  keystore_reason: '',
  can_configure: true,
  handwriting_ai: false,
  handwriting_ai_kind: 'none',
  handwriting_ai_reason: 'Set up AI to read and grade handwriting',
  local_model_for_handwriting: false,
};

vi.mock('@/api/setup', () => ({
  aiSetupQuery: {
    queryKey: ['setup', 'ai'],
    queryFn: async () => ({ ...setup }),
  },
  healthQuery: {
    queryKey: ['setup', 'health'],
    queryFn: async () => ({
      status: 'degraded',
      platform: 'darwin',
      checks: [
        {
          name: 'GraderCraft',
          status: 'ready',
          detail: 'Version 0.1.0.',
          impact: '',
          fix: '',
        },
        {
          name: 'Local AI (Ollama)',
          status: 'degraded',
          detail: 'Running, without its model.',
          impact: 'The local model can’t be used.',
          fix: 'ollama pull qwen3.5:9b',
        },
      ],
    }),
  },
  chooseProvider: vi.fn(),
  chooseHandwriting: vi.fn(),
  addService: vi.fn(),
  testProvider: vi.fn(),
  forgetKey: vi.fn(),
  removeProvider: vi.fn(),
  withdrawConsent: vi.fn(),
}));

let root: Root;
let container: HTMLDivElement;
let client: QueryClient;

async function settle() {
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

function button(text: string, within: ParentNode = container) {
  return [...within.querySelectorAll('button')].find(
    (item) => item.textContent?.trim() === text
  )!;
}

async function click(element: HTMLElement) {
  await act(async () => element.click());
  await settle();
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(chooseProvider).mockReset();
  vi.mocked(addService).mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <SetupPage />
      </QueryClientProvider>
    )
  );
  await settle();
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  client.clear();
  vi.unstubAllGlobals();
});

it('shows why the AI cannot be used, and how to fix this computer', () => {
  expect(container.textContent).toContain('Ollama is not running.');
  expect(container.textContent).toContain('ollama pull qwen3.5:9b');
  expect(container.querySelectorAll('pre')).toHaveLength(1);
});

it('asks for consent before a cloud provider is used', async () => {
  vi.mocked(chooseProvider).mockResolvedValue({
    ...setup,
    provider: 'anthropic',
  });
  const row = [...container.querySelectorAll('li')].find((item) =>
    item.textContent?.startsWith('Anthropic')
  )!;
  await click(button('Use', row));
  expect(chooseProvider).not.toHaveBeenCalled();
  expect(container.textContent).toContain(
    'Send student work to api.anthropic.com?'
  );
  await click(button('Send student work to api.anthropic.com', row));
  expect(chooseProvider).toHaveBeenCalledWith('anthropic', true);
});

it('adds a service with its key, then clears the key box', async () => {
  vi.mocked(addService).mockResolvedValue({
    ok: true,
    lines: ['OpenAI is reachable and answering.'],
  });
  const select = container.querySelector<HTMLSelectElement>('#setup-service')!;
  await act(async () => {
    select.value = 'openai';
    select.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await settle();
  const key = container.querySelector<HTMLInputElement>('#setup-key')!;
  expect(key.type).toBe('password');
  await act(async () => {
    const setter = Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value'
    )!.set!;
    setter.call(key, 'sk-test');
    key.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await settle();
  await click(button('Add and test'));
  expect(addService).toHaveBeenCalledWith('openai', 'sk-test');
  expect(key.value).toBe('');
  expect(container.textContent).toContain('OpenAI is reachable and answering.');
});

it('lists the three ways to read and grade handwriting, assistant first', () => {
  const section = container.querySelector(
    '[aria-labelledby=setup-handwriting]'
  )!;
  const items = [...section.querySelectorAll('li')].map(
    (item) => item.textContent ?? ''
  );
  expect(items).toHaveLength(3);
  expect(items[0]).toContain('Your AI assistant');
  expect(items[0]).toContain('your own subscription');
  expect(items[1]).toContain('API key');
  expect(items[1]).toContain('Pay per use');
  expect(items[2]).toContain('local model');
  expect(items[2]).toContain('Weaker for handwriting');
  expect(section.textContent).toContain(
    'Built-in AI is off. Set up AI to read and grade handwriting.'
  );
});

it('turns on the local model for handwriting only through the switch', async () => {
  const on = {
    handwriting_ai: true,
    handwriting_ai_kind: 'local',
    local_model_for_handwriting: true,
  };
  const off = { ...setup };
  // The page refetches after the change, so the server's answer must change too.
  vi.mocked(chooseHandwriting).mockImplementation(async () => ({
    ...Object.assign(setup, on),
  }));
  const box = container.querySelector<HTMLInputElement>(
    '[aria-labelledby=setup-handwriting] input[type=checkbox]'
  )!;
  expect(box.checked).toBe(false);
  expect(box.parentElement?.textContent).toContain(
    'Use the local model for handwriting anyway (weaker)'
  );
  await click(box);
  expect(chooseHandwriting).toHaveBeenCalledWith(true);
  expect(container.textContent).toContain(
    'Built-in AI is on: a local model, weaker for handwriting.'
  );
  Object.assign(setup, off);
});

it('says when a key was not removed, and when consent was not withdrawn', async () => {
  vi.mocked(forgetKey).mockRejectedValue(new Error('The Keychain is locked.'));
  const row = [...container.querySelectorAll('li')].find((item) =>
    item.textContent?.startsWith('Anthropic')
  )!;
  await click(button('Forget key', row));
  expect(forgetKey).not.toHaveBeenCalled();
  await click([...row.querySelectorAll('button')].at(-2)!);
  expect(forgetKey).toHaveBeenCalledWith('anthropic');
  expect(row.querySelector('[role=alert]')?.textContent).toContain(
    'The Keychain is locked.'
  );

  vi.mocked(withdrawConsent).mockRejectedValue(new Error('Not saved.'));
  await act(async () =>
    client.setQueryData(['setup', 'ai'], {
      ...setup,
      cloud: true,
      consent_given: true,
    })
  );
  await settle();
  await click(button('Withdraw consent'));
  expect(container.textContent).toContain('Not saved.');
});
