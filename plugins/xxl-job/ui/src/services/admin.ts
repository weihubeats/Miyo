import { sidecarRequest } from './sidecar'
import type {
  AdminDeleteData,
  AdminDuplicateData,
  AdminInstanceView,
  AdminListData,
  AdminSaveData,
  AdminSaveParams,
  AdminSetDefaultData,
  AdminTestData,
  AdminTestParams,
  SessionLoginData,
  SessionStatusData,
} from '../types'

export const adminApi = {
  list: () => sidecarRequest<AdminListData>('admin.list'),
  get: (instanceId: string) => sidecarRequest<AdminInstanceView>('admin.get', { instance_id: instanceId }),
  save: (params: AdminSaveParams) => sidecarRequest<AdminSaveData>('admin.save', { ...params }),
  remove: (instanceId: string) =>
    sidecarRequest<AdminDeleteData>('admin.delete', { instance_id: instanceId, confirm: true }),
  duplicate: (instanceId: string, name?: string) =>
    sidecarRequest<AdminDuplicateData>('admin.duplicate', {
      instance_id: instanceId,
      ...(name ? { name } : {}),
    }),
  setDefault: (instanceId: string) =>
    sidecarRequest<AdminSetDefaultData>('admin.set_default', { instance_id: instanceId }),
  test: (params: AdminTestParams) => sidecarRequest<AdminTestData>('admin.test', { ...params }),
  login: (instanceId: string) =>
    sidecarRequest<SessionLoginData>('session.login', { instance_id: instanceId }),
  logout: (instanceId: string) =>
    sidecarRequest<SessionStatusData>('session.logout', { instance_id: instanceId }),
  status: (instanceId: string) =>
    sidecarRequest<SessionStatusData>('session.status', { instance_id: instanceId }),
}
