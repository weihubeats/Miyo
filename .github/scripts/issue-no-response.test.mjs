import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { describe, it } from 'node:test';
import {
  AUTO_CLOSED_LABEL,
  STALE_LABEL,
  WAITING_LABEL,
  backfillOpenIssues,
  classify,
  decide,
  decideFromThread,
  triageComment,
} from './issue-no-response.mjs';

const ISSUE_235 = `已在 v0.0.78 修复。

设置 → 网络与代理里，代理地址输入框现在一直显示在「启用代理」开关下面。先填写 http://127.0.0.1:7890，再打开开关。

更新到 0.0.78 后重新打开设置页即可。`;

describe('classify', () => {
  it('treats a fix note that asks the reporter to upgrade as waiting', () => {
    assert.equal(classify(ISSUE_235), 'wait');
    assert.equal(classify('升级到最新版本'), 'wait');
    assert.equal(classify('Please update to the latest version.'), 'wait');
  });

  it('leaves the clock off when the maintainer still owns the next step', () => {
    assert.equal(classify('ok 我看看'), 'clear');
    assert.equal(classify('稍等发布一个版本，已知问题'), 'clear');
    assert.equal(classify('我稍后发布一个新版本'), 'clear');
    assert.equal(classify('fix'), 'clear');
    assert.equal(classify('Fixed in v0.0.78.'), 'clear');
    assert.equal(classify('这个请求已经修好了'), 'clear');
    assert.equal(classify('已处理申请'), 'clear');
    assert.equal(classify('不再试了'), 'clear');
  });

  it('recognizes a direct ask, including a question without an ask-word', () => {
    assert.equal(classify('请把日志发上来'), 'wait');
    assert.equal(classify('麻烦再试一次'), 'wait');
    assert.equal(classify('启动失败吗'), 'wait');
    assert.equal(classify('启动失败吗。'), 'wait');
    assert.equal(classify('Can you retry?'), 'wait');
    assert.equal(classify('Could you send the log?'), 'wait');
  });

  it('lets the explicit commands override the wording', () => {
    assert.equal(classify('请把日志发上来\n\n/keep'), 'clear');
    assert.equal(classify('ok 我看看 /wait'), 'wait');
    assert.equal(classify('/waiting'), 'clear');
  });
});

describe('decide', () => {
  const base = {
    isPullRequest: false,
    isBot: false,
    issueAuthorAssociation: 'NONE',
    issueAuthor: 'luzj',
    commenter: 'weihubeats',
    commenterAssociation: 'OWNER',
    commentBody: ISSUE_235,
  };

  it('ignores pull requests, bots, owner-filed issues, and other reporters', () => {
    assert.equal(decide({ ...base, isPullRequest: true }), 'ignore');
    assert.equal(decide({ ...base, isBot: true }), 'ignore');
    assert.equal(decide({ ...base, issueAuthorAssociation: 'OWNER' }), 'ignore');
    assert.equal(
      decide({ ...base, commenter: 'someone', commenterAssociation: 'NONE' }),
      'ignore',
    );
  });

  it('clears as soon as the reporter replies', () => {
    assert.equal(
      decide({ ...base, commenter: 'luzj', commenterAssociation: 'NONE', commentBody: '好的' }),
      'author',
    );
  });

  it('follows the maintainer comment', () => {
    assert.equal(decide(base), 'wait');
    assert.equal(decide({ ...base, commentBody: 'ok 我看看' }), 'clear');
    assert.equal(
      decide({ ...base, commenterAssociation: 'COLLABORATOR', commentBody: '请再试一次' }),
      'wait',
    );
  });
});

describe('decideFromThread', () => {
  const issue = {
    number: 235,
    author_association: 'NONE',
    user: { login: 'luzj' },
    labels: [{ name: 'bug' }],
  };

  it('uses the last human comment and skips the bot reminder', () => {
    assert.equal(
      decideFromThread(issue, [
        { user: { login: 'weihubeats', type: 'User' }, author_association: 'OWNER', body: ISSUE_235 },
        {
          user: { login: 'github-actions[bot]', type: 'Bot' },
          author_association: 'NONE',
          body: 'This issue has had no feedback for 14 days.',
        },
      ]),
      'wait',
    );
  });

  it('ignores a thread that has no human comment', () => {
    assert.equal(
      decideFromThread(issue, [
        {
          user: { login: 'github-actions[bot]', type: 'Bot' },
          author_association: 'NONE',
          body: 'This issue has had no feedback for 14 days.',
        },
      ]),
      'ignore',
    );
  });

  it('clears once the reporter is the last human to speak', () => {
    assert.equal(
      decideFromThread(issue, [
        { user: { login: 'weihubeats', type: 'User' }, author_association: 'OWNER', body: '请再试一次' },
        { user: { login: 'luzj', type: 'User' }, author_association: 'NONE', body: '好了' },
      ]),
      'author',
    );
  });
});

describe('triageComment', () => {
  function contextFor(issue, comment) {
    return {
      repo: { owner: 'weihubeats', repo: 'Miyo' },
      payload: { issue, comment },
    };
  }

  function github() {
    const calls = [];
    return {
      calls,
      rest: {
        issues: {
          async getLabel({ name }) {
            calls.push(['getLabel', name]);
            const error = new Error('Not Found');
            error.status = 404;
            throw error;
          },
          async createLabel(spec) {
            calls.push(['createLabel', spec.name]);
          },
          async addLabels(args) {
            calls.push(['addLabels', args.labels.join(',')]);
          },
          async removeLabel(args) {
            calls.push(['removeLabel', args.name]);
            if (args.name === 'missing') {
              const error = new Error('Not Found');
              error.status = 404;
              throw error;
            }
          },
          async update(args) {
            calls.push(['update', args.state, args.state_reason]);
          },
        },
      },
    };
  }

  it('does not touch the API for a bot comment', async () => {
    const gh = github();
    const action = await triageComment({
      github: gh,
      context: contextFor(
        { number: 1, author_association: 'NONE', user: { login: 'luzj' }, labels: [] },
        { user: { login: 'github-actions[bot]', type: 'Bot' }, author_association: 'NONE', body: 'ping' },
      ),
    });
    assert.equal(action, 'ignore');
    assert.deepEqual(gh.calls, []);
  });

  it('labels an ask and drops a previous stale mark', async () => {
    const gh = github();
    const action = await triageComment({
      github: gh,
      context: contextFor(
        {
          number: 235,
          author_association: 'NONE',
          user: { login: 'luzj' },
          labels: [{ name: STALE_LABEL }],
        },
        {
          user: { login: 'weihubeats', type: 'User' },
          author_association: 'OWNER',
          body: ISSUE_235,
        },
      ),
    });
    assert.equal(action, 'wait');
    assert.ok(gh.calls.some((call) => call[0] === 'addLabels' && call[1] === WAITING_LABEL));
    assert.ok(gh.calls.some((call) => call[0] === 'removeLabel' && call[1] === STALE_LABEL));
  });

  it('reopens an auto-closed issue when the reporter replies', async () => {
    const gh = github();
    const action = await triageComment({
      github: gh,
      context: contextFor(
        {
          number: 235,
          state: 'closed',
          author_association: 'NONE',
          user: { login: 'luzj' },
          labels: [{ name: AUTO_CLOSED_LABEL }, { name: WAITING_LABEL }],
        },
        { user: { login: 'luzj', type: 'User' }, author_association: 'NONE', body: '还在' },
      ),
    });
    assert.equal(action, 'author');
    assert.deepEqual(
      gh.calls.find((call) => call[0] === 'update'),
      ['update', 'open', 'reopened'],
    );
    assert.ok(gh.calls.some((call) => call[0] === 'removeLabel' && call[1] === AUTO_CLOSED_LABEL));
  });

  it('does not reopen an issue a person closed', async () => {
    const gh = github();
    const action = await triageComment({
      github: gh,
      context: contextFor(
        {
          number: 94,
          state: 'closed',
          author_association: 'NONE',
          user: { login: 'tmlh98' },
          labels: [{ name: 'enhancement' }],
        },
        { user: { login: 'tmlh98', type: 'User' }, author_association: 'NONE', body: '还有问题' },
      ),
    });
    assert.equal(action, 'author');
    assert.equal(gh.calls.some((call) => call[0] === 'update'), false);
  });
});

describe('backfillOpenIssues', () => {
  it('labels an open issue whose last human reply is an ask', async () => {
    const calls = [];
    const github = {
      calls,
      rest: {
        issues: {
          async getLabel() {
            return { data: {} };
          },
          async addLabels(args) {
            calls.push(['addLabels', args.issue_number, args.labels.join(',')]);
          },
          async removeLabel(args) {
            calls.push(['removeLabel', args.issue_number, args.name]);
          },
          listForRepo() {},
          listComments() {},
        },
      },
      async paginate(fn, args) {
        if (fn === github.rest.issues.listForRepo) {
          return [
            {
              number: 235,
              author_association: 'NONE',
              user: { login: 'luzj' },
              labels: [{ name: 'bug' }],
            },
            { number: 99, pull_request: {}, labels: [] },
            {
              number: 7,
              author_association: 'OWNER',
              user: { login: 'weihubeats' },
              labels: [],
            },
          ];
        }
        if (args.issue_number === 235) {
          return [
            {
              user: { login: 'weihubeats', type: 'User' },
              author_association: 'OWNER',
              body: ISSUE_235,
            },
          ];
        }
        return [];
      },
    };
    const result = await backfillOpenIssues({
      github,
      context: { repo: { owner: 'weihubeats', repo: 'Miyo' } },
      core: { info() {}, summary: { addHeading() { return this; }, addRaw() { return this; }, async write() {} } },
    });
    assert.deepEqual(result, { labeled: 1, scanned: 2 });
    assert.deepEqual(calls, [['addLabels', 235, WAITING_LABEL]]);
  });
});

describe('workflow copy', () => {
  const yml = readFileSync(new URL('../workflows/issue-no-response.yml', import.meta.url), 'utf8');

  it('closes only waiting issues, on the 14+7 day clock, and speaks English', () => {
    assert.match(yml, /only-issue-labels:\s*waiting-for-author/);
    assert.match(yml, /stale-issue-label:\s*stale/);
    assert.match(yml, /close-issue-label:\s*auto-closed/);
    assert.match(yml, /days-before-issue-stale:\s*14/);
    assert.match(yml, /days-before-issue-close:\s*7/);
    assert.match(yml, /days-before-pr-stale:\s*-1/);
    assert.match(yml, /days-before-pr-close:\s*-1/);
    assert.match(yml, /exempt-issue-labels:\s*pinned,security/);
    assert.match(yml, /This issue has had no feedback for 14 days\./);
    assert.match(yml, /Closed after 21 days without feedback\./);
    assert.doesNotMatch(yml.slice(yml.indexOf('stale-issue-message')), /[\u4e00-\u9fff]/);
  });
});
