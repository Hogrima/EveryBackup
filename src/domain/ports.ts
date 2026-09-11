/** Future production adapters. Never report an unimplemented capability as available. */
export interface SnapshotProvider {
  create(roots: string[]): Promise<{ translatedRoots: string[]; dispose(): Promise<void> }>
}
export interface SecretStore {
  put(secret: string): Promise<string>
  get(reference: string): Promise<string>
  remove(reference: string): Promise<void>
}
export interface ServiceHost {
  status(): Promise<'not-installed' | 'stopped' | 'running'>
  install(): Promise<void>
  uninstall(): Promise<void>
}
export interface TransportProvider {
  probe(): Promise<void>
  put(localFile: string, remoteKey: string): Promise<void>
  get(remoteKey: string, localFile: string): Promise<void>
  commit(stagingKey: string, finalKey: string): Promise<void>
}
export interface EventAction {
  kind: 'execute' | 'service-start' | 'service-stop' | 'notify' | 'shutdown'
  timeoutMs: number
  onFailure: 'abort' | 'continue'
  executable?: string
  args?: string[]
}
