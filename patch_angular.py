"""Show the condition report ratio in the Angular footer."""

from pathlib import Path

base = Path('examples/petclinic-angular')

# --- service ---------------------------------------------------------------
path = base / 'src/app/core/api-health.service.ts'
text = path.read_text()

old = '''/** `/actuator/loggers`: the root logger drives the level chip in the footer. */'''
new = '''/** `/actuator/conditions`: how many conditional configurations applied. */
interface ConditionsReport {
  contexts?: Record<
    string,
    {
      positiveMatches?: Record<string, unknown[]>;
      negativeMatches?: Record<string, unknown[]>;
    }
  >;
}

/** Positive and negative condition evaluations of one context. */
export interface ConditionCounts {
  positive: number;
  negative: number;
}

/** `/actuator/loggers`: the root logger drives the level chip in the footer. */'''
assert old in text, 'types'
text = text.replace(old, new, 1)

old = '''  /** Effective level of the `ROOT` logger, e.g. `INFO`; `null` when unknown. */
  readonly rootLogLevel = signal<string | null>(null);'''
new = '''  /** Effective level of the `ROOT` logger, e.g. `INFO`; `null` when unknown. */
  readonly rootLogLevel = signal<string | null>(null);
  /** Condition evaluations of the application context; `null` when unknown. */
  readonly conditions = signal<ConditionCounts | null>(null);'''
assert old in text, 'signal'
text = text.replace(old, new, 1)

old = '''            loggers: this.http
              .get<LoggersReport>(`${this.actuatorBaseUrl}/actuator/loggers`)
              .pipe(
                map((report) => rootLevelOf(report)),
                catchError(() => of(null)),
              ),
          }),'''
new = '''            loggers: this.http
              .get<LoggersReport>(`${this.actuatorBaseUrl}/actuator/loggers`)
              .pipe(
                map((report) => rootLevelOf(report)),
                catchError(() => of(null)),
              ),
            conditions: this.http
              .get<ConditionsReport>(`${this.actuatorBaseUrl}/actuator/conditions`)
              .pipe(
                map((report) => conditionCounts(report)),
                catchError(() => of(null)),
              ),
          }),'''
assert old in text, 'forkJoin'
text = text.replace(old, new, 1)

old = '''      .subscribe(({ health, info, requestCount, events, jobs, beans, loggers }) => {'''
new = '''      .subscribe(({ health, info, requestCount, events, jobs, beans, loggers, conditions }) => {'''
assert old in text, 'subscribe'
text = text.replace(old, new, 1)

old = '''        if (loggers !== null) {
          this.rootLogLevel.set(loggers);
        }'''
new = '''        if (loggers !== null) {
          this.rootLogLevel.set(loggers);
        }
        if (conditions !== null) {
          this.conditions.set(conditions);
        }'''
assert old in text, 'set'
text = text.replace(old, new, 1)

old = '''function rootLevelOf(report: LoggersReport): string | null {'''
new = '''function conditionCounts(report: ConditionsReport): ConditionCounts | null {
  const context = report.contexts?.['application'];
  if (!context) {
    return null;
  }
  return {
    positive: matchedNames(context.positiveMatches),
    negative: matchedNames(context.negativeMatches),
  };
}

/** Each condition is recorded per evaluation, so entries count, not keys. */
function matchedNames(matches: Record<string, unknown[]> | undefined): number {
  return Object.values(matches ?? {}).reduce(
    (total, evaluations) => total + (evaluations?.length ?? 0),
    0,
  );
}

function rootLevelOf(report: LoggersReport): string | null {'''
assert old in text, 'helper'
text = text.replace(old, new, 1)
path.write_text(text)

# --- footer ----------------------------------------------------------------
path = base / 'src/app/app.ts'
text = path.read_text()
old = '''    const logLevel = this.apiHealth.rootLogLevel();
    if (logLevel !== null) parts.push(`log ${logLevel}`);'''
new = '''    const logLevel = this.apiHealth.rootLogLevel();
    if (logLevel !== null) parts.push(`log ${logLevel}`);
    const conditions = this.apiHealth.conditions();
    if (conditions !== null && conditions.positive + conditions.negative > 0) {
      parts.push(`${conditions.positive}/${conditions.positive + conditions.negative} reglas`);
    }'''
assert old in text, 'footer'
text = text.replace(old, new, 1)
path.write_text(text)
print('angular service + footer')
