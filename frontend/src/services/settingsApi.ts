//! Settings API endpoints

import { getWsClient } from './ws';
import type { WsMessage } from './ws';
import type { SettingsGetResponse, SettingsUpdateParams, SettingsUpdateResponse } from '../types/settings';

export async function settingsGet(): Promise<SettingsGetResponse> {
  const response: WsMessage = await getWsClient().send('settings.get', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as SettingsGetResponse;
  }
  throw new Error('Invalid response');
}

export async function settingsUpdate(params: SettingsUpdateParams): Promise<SettingsUpdateResponse> {
  const response: WsMessage = await getWsClient().send('settings.update', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as SettingsUpdateResponse;
  }
  throw new Error('Invalid response');
}