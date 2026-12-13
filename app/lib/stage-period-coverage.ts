/** Part d'une période officielle encore libre (pur, sans DB). */

type DateRange = { periodStart: string; periodEnd: string };

const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;

/**
 * Première plage de jours ouvrés (lundi–vendredi) de la période qu'aucun stage ne couvre.
 * `null` : tous les jours ouvrés sont pris.
 */
export function firstFreeRangeInPeriod(period: DateRange, booked: DateRange[]): DateRange | null {
  const start = period.periodStart.slice(0, 10);
  const end = period.periodEnd.slice(0, 10);
  if (!ISO_DATE.test(start) || !ISO_DATE.test(end)) return null;

  let first = "";
  let last = "";
  const cursor = new Date(`${start}T12:00:00Z`);
  for (let day = start; day <= end; day = cursor.toISOString().slice(0, 10)) {
    const weekday = cursor.getUTCDay();
    cursor.setUTCDate(cursor.getUTCDate() + 1);
    if (weekday === 0 || weekday === 6) continue;
    const taken = booked.some(
      (b) => day >= b.periodStart.slice(0, 10) && day <= b.periodEnd.slice(0, 10),
    );
    if (taken) {
      if (first) break;
      continue;
    }
    if (!first) first = day;
    last = day;
  }
  return first ? { periodStart: first, periodEnd: last } : null;
}
