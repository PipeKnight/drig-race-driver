// 0xA6CE40: read the workers and jobs from the configuration, then launch every job on its
// worker thread with a log line before and after.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

void JobSystem::start(ConfigNode* config)
{
    load_workers(config);
    load_jobs(config);
    JobMap::iterator end = jobs.end();
    for (JobMap::iterator it = jobs.begin(); it != end; ++it) {
        Job* job = it->second;
        Worker* worker = it->first;
        if (job->log)
            job->log->print("[EXP]: = %s Task Starting\n", job->name);
        worker->launch(run_job_thread, job);
        if (job->log)
            job->log->print("[EXP]: = %s Starting Complete\n", job->name);
    }
}
