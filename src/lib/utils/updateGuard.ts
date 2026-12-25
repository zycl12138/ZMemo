export const UPDATE_DEFERRED_PREFIX = 'UPDATE_DEFERRED:';

export interface WindowDraftSafetyResult {
  safe: boolean;
  reason?: string;
}

export interface UpdateDraftProbeEvent {
  requestId: string;
  version: string;
  phase: 'pre-download' | 'pre-install';
}

export interface UpdateDraftReplyEvent {
  requestId: string;
  windowLabel: string;
  safe: boolean;
  reason?: string;
}

export interface UpdateDraftReadyEvent {
  windowLabel: string;
}

export interface DrawerDraftState {
  onboardingActive: boolean;
  isComposingInput: boolean;
  quickInput: string;
  expandedNoteDirty: boolean;
  expandedNoteSaving?: boolean;
  hasInlineConflict?: boolean;
  newGroupDraft?: string;
}

export interface StickyDraftState {
  singleDirty: boolean;
  hasSaveTimer: boolean;
  singleSaveInFlight: boolean;
  hasSaveError: boolean;
  quickAdd: string;
  isComposing: boolean;
  hasRemindEditing: boolean;
}

export function evaluateDrawerDraftSafety(state: DrawerDraftState): WindowDraftSafetyResult {
  if (state.onboardingActive) {
    return { safe: false, reason: '正在进行入门指引，已暂缓自动更新' };
  }
  if (state.isComposingInput || state.quickInput.trim().length > 0) {
    return { safe: false, reason: '抽屉速记输入框有未保存草稿，已暂缓自动更新' };
  }
  if (state.expandedNoteSaving) {
    return { safe: false, reason: '抽屉备忘正在保存，已暂缓自动更新' };
  }
  if (state.hasInlineConflict) {
    return { safe: false, reason: '抽屉存在待处理的冲突草稿，已暂缓自动更新' };
  }
  if (state.expandedNoteDirty) {
    return { safe: false, reason: '抽屉备忘有未保存草稿，已暂缓自动更新' };
  }
  if (state.newGroupDraft && state.newGroupDraft.trim().length > 0) {
    return { safe: false, reason: '新建分组输入有未保存内容，已暂缓自动更新' };
  }
  return { safe: true };
}

export function evaluateStickyDraftSafety(state: StickyDraftState): WindowDraftSafetyResult {
  if (state.singleSaveInFlight || state.hasSaveTimer) {
    return { safe: false, reason: '桌面便签正在保存草稿，已暂缓自动更新' };
  }
  if (state.hasSaveError) {
    return { safe: false, reason: '桌面便签存在未保存的草稿或冲突，已暂缓自动更新' };
  }
  if (state.singleDirty) {
    return { safe: false, reason: '桌面便签有未保存草稿，已暂缓自动更新' };
  }
  if (state.isComposing || state.quickAdd.trim().length > 0) {
    return { safe: false, reason: '桌面速记/列表输入框有未保存草稿，已暂缓自动更新' };
  }
  if (state.hasRemindEditing) {
    return { safe: false, reason: '桌面便签正在编辑提醒时间，已暂缓自动更新' };
  }
  return { safe: true };
}

function extractErrorText(err: unknown): string {
  if (err instanceof Error && err.message.trim()) return err.message.trim();
  if (typeof err === 'string' && err.trim()) return err.trim();
  return '';
}

export function isUpdateDeferredError(err: unknown): boolean {
  return extractErrorText(err).includes(UPDATE_DEFERRED_PREFIX);
}

export function formatUpdateDeferredMessage(err: unknown): string {
  const raw = extractErrorText(err);
  const idx = raw.indexOf(UPDATE_DEFERRED_PREFIX);
  if (idx >= 0) {
    const rest = raw.slice(idx + UPDATE_DEFERRED_PREFIX.length).trim();
    if (rest) return rest;
  }
  return '检测到未保存草稿，已暂缓自动更新';
}

export interface ProbeWindowsDraftSafetyOptions {
  requestId: string;
  version: string;
  phase?: 'pre-download' | 'pre-install';
  expectedWindowLabels: readonly string[];
  timeoutMs?: number;
  emitProbe: (payload: UpdateDraftProbeEvent) => Promise<void>;
  listenReply: (handler: (reply: UpdateDraftReplyEvent) => void) => Promise<() => void>;
  setTimeoutFn?: (cb: () => void, ms: number) => ReturnType<typeof setTimeout>;
  clearTimeoutFn?: (id: ReturnType<typeof setTimeout>) => void;
}

export interface ProbeWindowsDraftSafetyResult {
  safe: boolean;
  deferredReason: string | null;
  timedOut: boolean;
  missingWindows: string[];
}

/**
 * One-shot cross-window draft safety probe with timeout & failure deferral (zero polling).
 */
export async function probeWindowsDraftSafety(
  options: ProbeWindowsDraftSafetyOptions
): Promise<ProbeWindowsDraftSafetyResult> {
  const uniqueExpected = Array.from(new Set(options.expectedWindowLabels.filter(Boolean)));
  if (uniqueExpected.length === 0) {
    return { safe: true, deferredReason: null, timedOut: false, missingWindows: [] };
  }

  const expectedSet = new Set(uniqueExpected);
  const confirmedSafe = new Set<string>();
  const timeoutMs = options.timeoutMs ?? 1800;
  const setTimer = options.setTimeoutFn ?? ((cb, ms) => setTimeout(cb, ms));
  const clearTimer = options.clearTimeoutFn ?? ((id) => clearTimeout(id));

  let unlisten: (() => void) | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let settled = false;

  return new Promise<ProbeWindowsDraftSafetyResult>((resolve) => {
    const finish = (result: ProbeWindowsDraftSafetyResult): void => {
      if (settled) return;
      settled = true;
      if (timer !== null) {
        clearTimer(timer);
        timer = null;
      }
      if (unlisten) {
        try {
          unlisten();
        } catch {
          // Ignore unlisten errors
        }
        unlisten = null;
      }
      resolve(result);
    };

    const handleReply = (reply: UpdateDraftReplyEvent): void => {
      if (settled || !reply || reply.requestId !== options.requestId) return;
      if (!reply.safe) {
        finish({
          safe: false,
          deferredReason: reply.reason?.trim() || '检测到未保存草稿，已暂缓自动更新',
          timedOut: false,
          missingWindows: []
        });
        return;
      }
      if (expectedSet.has(reply.windowLabel)) {
        confirmedSafe.add(reply.windowLabel);
      }
      if (confirmedSafe.size >= expectedSet.size) {
        finish({
          safe: true,
          deferredReason: null,
          timedOut: false,
          missingWindows: []
        });
      }
    };

    void (async () => {
      try {
        unlisten = await options.listenReply(handleReply);
        if (settled) {
          unlisten();
          unlisten = null;
          return;
        }
        timer = setTimer(() => {
          const missing = uniqueExpected.filter((label) => !confirmedSafe.has(label));
          finish({
            safe: false,
            deferredReason: '等待其他窗口确认草稿状态超时，已安全暂缓更新',
            timedOut: true,
            missingWindows: missing
          });
        }, timeoutMs);

        await options.emitProbe({
          requestId: options.requestId,
          version: options.version,
          phase: options.phase ?? 'pre-download'
        });
      } catch {
        const missing = uniqueExpected.filter((label) => !confirmedSafe.has(label));
        finish({
          safe: false,
          deferredReason: '检查其他窗口草稿状态失败，已安全暂缓更新',
          timedOut: false,
          missingWindows: missing
        });
      }
    })();
  });
}
