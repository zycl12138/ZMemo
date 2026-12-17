export const REMINDER_OVERDUE_SUPPRESS_MS = 90_000;

export function formatReminderBubble(count?: number): string {
  if (typeof count === 'number' && Number.isFinite(count) && count > 1) {
    return `到点啦，有 ${Math.floor(count)} 件事要做哦`;
  }
  return '到点啦，有件事要做哦';
}

export function shouldSuppressOverdueAfterReminder(
  lastReminderSignalAt: number,
  now: number
): boolean {
  return lastReminderSignalAt > 0 && now - lastReminderSignalAt < REMINDER_OVERDUE_SUPPRESS_MS;
}
