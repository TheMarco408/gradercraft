import { queryOptions } from '@tanstack/react-query';
import { client, readData, serverClient, workspaceBase } from './client';
import type { components } from './schema';

export type HealthReport = components['schemas']['HealthReport'];
export type HealthCheck = components['schemas']['HealthCheck'];
export type AISetup = components['schemas']['AISetup'];
export type ProviderInfo = components['schemas']['ProviderInfo'];
export type ServiceChoice = components['schemas']['ServiceChoice'];
export type ConsentInfo = components['schemas']['ConsentInfo'];
export type TestResult = components['schemas']['TestResult'];

/**
 * Whether this computer is ready. A course's instructors ask through the
 * course; outside one, the server answers the person at this computer.
 */
export const healthQuery = queryOptions({
  queryKey: ['setup', 'health'],
  queryFn: async ({ signal }) =>
    readData(
      workspaceBase
        ? await client.GET('/api/setup/health', { signal })
        : await serverClient.GET('/api/help/health', { signal })
    ),
  staleTime: 60_000,
});

export const aiSetupQuery = queryOptions({
  queryKey: ['setup', 'ai'],
  queryFn: async ({ signal }) =>
    readData(await client.GET('/api/setup/ai', { signal })),
});

export async function chooseProvider(provider: string, acceptCloud = false) {
  return readData(
    await client.PUT('/api/setup/ai/provider', {
      body: { provider, accept_cloud: acceptCloud },
    })
  );
}

export async function chooseHandwriting(localModelForHandwriting: boolean) {
  return readData(
    await client.PUT('/api/setup/ai/handwriting', {
      body: { local_model_for_handwriting: localModelForHandwriting },
    })
  );
}

export async function withdrawConsent() {
  await client.DELETE('/api/setup/ai/consent');
}

export async function addService(name: string, key: string) {
  return readData(
    await client.POST('/api/setup/ai/services', { body: { name, key } })
  );
}

export async function testProvider(name: string, confirmSend: boolean) {
  return readData(
    await client.POST('/api/setup/ai/providers/{name}/test', {
      params: { path: { name } },
      body: { confirm_send: confirmSend },
    })
  );
}

export async function forgetKey(name: string) {
  await client.DELETE('/api/setup/ai/providers/{name}/key', {
    params: { path: { name } },
  });
}

export async function removeProvider(name: string) {
  await client.DELETE('/api/setup/ai/providers/{name}', {
    params: { path: { name } },
  });
}
