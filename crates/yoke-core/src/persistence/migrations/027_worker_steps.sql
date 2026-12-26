-- 1つの run に順に試行を結び付ける。実行中の試行は run ごとにも実行ごとにも1つまで。
DROP INDEX step_attempts_run;
CREATE INDEX step_attempts_run ON step_attempts(run_id) WHERE run_id IS NOT NULL;
CREATE UNIQUE INDEX step_attempts_running_run ON step_attempts(run_id) WHERE state='running';
