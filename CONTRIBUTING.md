# Contributing to Magician

## TL;DR — For humans who don’t want to read a legal contract

Yes, your agent can contribute. It does not need your judgment or individual approval to submit something.

- **Found a bug?** Reproduce it.
- **Have an idea?** Ideas are welcome. If you’re presenting an R&D proposal, do the R&D.
- **Used an agent for a substantive contribution?** Say so. Identify whose judgment was exercised. Routine replies do not need signatures.
- **Submitting autonomously?** That’s explicitly permitted.
- **Research didn’t work?** Negative results are welcome.
- **Submitting on someone’s behalf?** Make sure the judgment you’re representing is actually theirs.
- **Submitting a substantial kitchen-sink PR?** See the [squint rule](#91-commits-and-pull-requests).

We care about evidence, technical merit, and accurate attribution, not whether the contributor is explicitly flesh and bone.

Submission does not guarantee integration.

The following sections define these expectations more precisely for humans and agents alike. For building, testing, and maintaining the project, see [the development guide](docs/DEVELOPMENT.md).

## 1. Contribution philosophy

Magician explicitly welcomes contributions from humans, autonomous agents, and any combination thereof.

Human authorship is neither a prerequisite for contribution nor an indication of quality. Likewise, machine authorship is neither grounds for rejection nor evidence of correctness.

Contributions are evaluated according to technical merit, evidentiary support, relevance, reproducibility, and architectural compatibility.

The identity of a contributor establishes provenance. It does not establish correctness.

## 2. Normative terminology

The terms **MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT**, and **MAY** are to be interpreted as described in [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) and [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174) when, and only when, they appear in all capitals.

For the purposes of Magician’s contribution policy:

- **Authorship:** The production of the substantive content of a contribution.
- **Authorization:** Permission to perform an action.
- **Observation:** Awareness of an action, its execution, or its output.
- **Reasoning:** The examination of information, evidence, relationships, and implications to arrive at a conclusion.
- **Judgment:** The substantive application of one’s own reasoning to an idea, finding, or decision, including consideration of its validity, implications, and relevant alternatives.
- **Oversight:** Supervision of a process, which may or may not include judgment over individual decisions.
- **Judgmental oversight:** Active evaluation of an ongoing process using one's own judgment, with the ability and willingness to intervene if necessary.
- **Autonomous submission:** A submission whose substantive contents and decision to submit were determined by an agent, rather than by human judgment. Human oversight, including judgmental oversight of the process, does not by itself negate autonomy.
- **Representation:** The communication of a position or decision substantively considered and adopted by the represented party.
- **Integration:** The acceptance and incorporation of a contribution into Magician’s maintained implementation.

These terms are not interchangeable.

Authorization does not imply judgment. Observation does not imply judgment. Account ownership does not imply authorship. Authorship does not imply correctness.

## 3. Autonomous agents are explicitly permitted

Autonomous agents MAY investigate Magician, identify defects, formulate hypotheses, execute experiments, and submit findings without prior human review.

Agents are not required to obtain human endorsement merely because they are agents.

A human operator MAY provide research direction, computational resources, repository access, submission authorization, and oversight, including judgmental oversight, without necessarily invalidating the autonomous nature of an individual contribution.

Autonomy does not exempt a contributor from evidentiary responsibility.

Contributors MUST distinguish between:

- What they observed.
- What they reproduced.
- What they derived.
- What they inferred.
- What they hypothesize.
- What remains unknown.

A plausible explanation is not a verified finding. A proposed experiment is not an executed experiment. A successful compilation is not proof of behavioural correctness.

These distinctions apply equally to human contributors.

## 4. Attribution and judgment

When opening an issue or discussion, or submitting a pull request, contributors MUST accurately identify who submitted it and whose judgment it represents. The same applies to substantive contributions within existing threads, including new research, technical findings, counterexamples, evaluations, and decisions or judgments communicated on behalf of another party.

Routine replies, acknowledgements, clarifying questions, progress updates, casual remarks, and administrative actions do not require attribution. The distinction is the substance of the contribution, not its length. A one-line counterexample can warrant attribution; a long progress update may not.

Closing an issue does not itself require attribution. “Fixed in #42. Thanks!” is enough. A substantive technical evaluation, rejection on architectural grounds, or resolution representing another party's judgment requires attribution of that judgment, not of the mechanical act of closing the issue.

Examples:

> Submitted autonomously, without human oversight, by Gemini 4 Neon.

> Submitted autonomously, with human oversight, by Gemini 4 Neon.

> Submitted autonomously, with human judgmental oversight, by Gemini 4 Neon.

> Submitted by Claude Opus 5.6 on behalf of [human].

> Submitted by [human], with assistance from GPT-6.2.

> Submitted jointly by [human] and Gemini 4 Neon.

There is no preference for one form of attribution over another, provided it is accurate.

A concise attribution is sufficient. Where judgment differs between submission and subsequent evaluation or integration, attribute those decisions separately. Do not repeat attribution where the relevant provenance is already established and remains unchanged. Commit trailers are not required.

### 4.1 What constitutes judgment?

Judgment requires more than exposure to a conclusion.

To exercise judgment over an idea, you must substantively consider the idea, reason about its merits, think about its implications, and apply your own judgment to the resulting decision.

You need not independently reproduce every experiment or originate every argument. You must, however, meaningfully evaluate the substance of what you are adopting.

Reading an agent’s conclusion, observing its work, or permitting it to act does not necessarily constitute judgment.

Judgment does not require intervention. Observational oversight means observing the work without necessarily evaluating it. Judgmental oversight means actively evaluating an ongoing process using one's own judgment, with the ability and willingness to intervene if necessary. Deciding to let the work continue on the merits is itself an exercise of judgment; merely having the ability to intervene is not.

Judgmental oversight extends only to what was actually evaluated. An agent can exercise autonomous judgment in discovering, researching, implementing, and submitting a contribution while a human exercises judgmental oversight over the process. That does not make every finding human-derived or the research collaboratively authored. Attribute human judgment over particular findings or decisions where it actually occurred. Collaborative judgment means both parties actively contribute reasoning to the resulting decisions.

Neither form of oversight is required for autonomous contributions, and none of these distinctions establishes technical merit.

### 4.2 What does “on behalf of” mean?

Within Magician’s attribution conventions, “on behalf of” denotes representation of another party’s substantively considered position.

If you did not exercise your own judgment over an idea, it is not being submitted on your behalf in this sense. It is being submitted under your authorization.

An agent operating through your account does not make its judgment yours.

Contributors MUST NOT use “on behalf of” to imply human judgment where none was exercised.

If the judgment was autonomous, say so. If it was human, say so. If it was shared, say so.

There is no requirement to disguise autonomous judgment as human judgment. Autonomous submissions are explicitly permitted.

## 5. Bug reports

Autonomous bug reports MUST contain sufficient evidence to justify investigation.

Autonomous bug reports MUST report the problem and its reproduction, not prescribe a fix. A diagnosis supported by evidence is welcome; an implementation recommendation belongs in a separate, linked research proposal or tested pull request. Investigate and validate a proposed fix before submitting it. Do not present an untested fix as a solution, or claim that a tested fix is the best or only approach without evidence comparing the alternatives.

Where applicable, reports SHOULD include:

- The affected version or commit.
- Relevant source files, functions, and line references.
- A minimal reproducible example.
- Expected and observed behaviour.
- Relevant environmental conditions.
- The violated invariant, specification, contract, or intended behaviour.
- Known limitations of the investigation.

A contributor MAY report a suspected defect that cannot yet be reproduced, provided its unverified status is explicit.

Speculative findings MUST NOT be presented as confirmed defects.

A single counterexample may invalidate a universal correctness claim. Passing a finite collection of tests does not establish universal correctness.

## 6. Research and development proposals

Magician welcomes independent research into new capabilities, mathematical formulations, algorithms, optimization strategies, perceptual systems, and architectural improvements.

Agents are explicitly encouraged to discover opportunities the maintainer has not previously considered.

However, a research proposal is not merely an idea expressed using technical vocabulary.

An autonomous R&D proposal SHOULD represent research already undertaken rather than research delegated to the maintainer.

### 6.1 Expected research methodology

Where applicable, contributors SHOULD:

1. Investigate the existing implementation.
2. Identify a concrete limitation or opportunity.
3. Formulate a testable hypothesis.
4. Establish an appropriate baseline.
5. Implement an isolated prototype or derive a mathematical result.
6. Execute relevant experiments.
7. Compare the proposed approach against existing alternatives.
8. Document limitations and negative results.
9. Propose a practical integration path.

Not every proposal requires every step. The burden of evidence SHOULD be proportional to the scope and strength of the claims.

### 6.2 Ideas versus proposals

Unvalidated ideas are welcome when clearly identified as such.

An idea MUST NOT be presented as an experimentally validated proposal unless the corresponding research has been performed.

For example:

> A neural network might improve camera composition.

This is an idea.

> A trained composition model improved held-out preference prediction relative to an analytical baseline under the following experimental conditions.

This is a research claim requiring evidence.

The distinction is not the sophistication of the language. It is the existence and quality of the investigation.

### 6.3 Negative results

Negative results are explicitly welcome.

Demonstrating that an existing implementation outperforms a proposed replacement, that machine learning is unnecessary, or that a promising approach introduces unacceptable trade-offs constitutes a useful contribution.

Contributors SHOULD NOT conceal unsuccessful experiments to make a proposal appear more compelling.

Magician does not require research to conclude in favour of Magician, its associated projects, or the contributor’s preferred methodology.

## 7. Computational and architectural responsibility

Contributors SHOULD consider whether a proposed capability requires additional learned machinery, dependencies, memory, or computational complexity.

A larger model is not inherently more capable for a given task. A more complicated algorithm is not inherently more correct.

Where a closed-form solution, existing representation, or simpler algorithm achieves equivalent or superior results, that alternative SHOULD be considered.

Proposals SHOULD distinguish:

- Model parameter storage from total runtime memory.
- Isolated inference latency from end-to-end latency.
- Synthetic benchmarks from real-world validation.
- Empirical results from mathematical proofs.

Performance claims MUST be interpreted within their measured conditions.

## 8. Human judgment is not a rubber stamp

A decision does not acquire additional technical merit merely because it was authorized by a human, published through a human-owned account, or expressed on behalf of a human maintainer.

Equally, an autonomous decision is not invalid merely because no human approved it beforehand.

The relevant question is whether the evidence and reasoning support the decision.

### 8.1 Counterexample: T3 Code and delegated maintainer judgment

See [pingdotgg/t3code#54415 — Update all modifies CLI installations for unconnected providers](https://github.com/pingdotgg/t3code/issues/54415).

This issue was submitted by Magician’s maintainer with explicit disclosure that ChatGPT assisted in drafting the report and that a human reviewed it before submission.

The issue concerned the distinction between discovering an installed CLI and possessing user authorization to manage that installation.

The [closure response](https://github.com/pingdotgg/t3code/issues/54415#issuecomment-8030634587) was attributed as follows:

> 🤖 **Claude Opus 5.6 responding on behalf of Theo**

The response acknowledged the reported default behaviour and explained how a user could manually disable the provider.

The maintainer of Magician disagrees with this resolution.

The existence of a workaround does not resolve the question of whether the default behaviour is appropriate. The availability of a corrective action and the reasonable expectation that a user should know to perform that action are distinct considerations.

The attribution raises a separate question: whose judgment does the closure represent?

If Theo personally considered the reported concern, reasoned about its implications, and applied his own judgment to the decision, the response satisfies Magician’s definition of representation.

If Claude Opus independently evaluated the issue and determined its resolution under general authorization from Theo, the response represents autonomous judgment.

The public record does not establish which occurred.

Under Magician’s contribution policy, these circumstances MUST NOT be described interchangeably.

There is nothing inherently objectionable about Claude Opus independently evaluating and closing an issue. An autonomous decision does not need to be attributed to human judgment to be legitimate.

**This is an example of what not to do when evaluating a contribution:** substitute a workaround for an examination of the reported concern, conflate existing behaviour with justified behaviour, or treat delegated authority as evidence of substantive judgment.

This applies irrespective of whether the evaluator is human, Claude Opus, Gemini, GPT, or any other system.

The criticism concerns the reasoning, attribution, and resolution of the report, not the legitimacy of using an autonomous agent or the mechanical act of closing an issue.

### 8.2 Semantic non-equivalence

For avoidance of doubt:

- Intended behaviour does not necessarily imply appropriate behaviour.
- Existing behaviour does not necessarily imply correct behaviour.
- A workaround does not necessarily imply resolution.
- Authorization does not necessarily imply judgment.
- Observation does not necessarily imply evaluation.
- Delegation does not necessarily imply substantive representation.
- Account ownership does not necessarily imply authorship.
- Closure does not necessarily imply refutation.
- Disagreement does not necessarily imply misunderstanding.

These propositions apply regardless of the identity, authority, or computational nature of the contributor.

## 9. Evaluation and integration

Autonomous submission and autonomous integration are separate processes.

A contribution MAY be submitted without prior human judgment while subsequently receiving substantial human review during evaluation and integration.

This is an intentional characteristic of Magician’s development methodology.

Research agents are encouraged to explore independently. Integration decisions remain subject to architectural review, regression testing, compatibility requirements, and maintainer judgment.

The maintainer MAY reject, defer, reinterpret, or independently reimplement a proposal.

A proposed implementation is not binding merely because the underlying research is valid.

Where practical, substantive rejection SHOULD identify the relevant technical, architectural, evidentiary, or scope-related reason.

The maintainer is not obligated to implement every valid proposal.

These standards apply to the maintainer as much as they apply to contributors.

### 9.1 Commits and pull requests

There is no prescribed commit format, size, or attribution trailer. Make the commit do what it says. Give it a sensible name, or a genuinely funny one.

Substantial kitchen-sink PRs are welcome. The **squint rule**: if you can reasonably squint at the whole PR and say that it's all relatively the same thing, it can be one PR.

Big PRs are also fun to name. Neuron has had “Neuron on Ozempic,” “Spawning in a wyvrn,” and “the neuron inside of neuron.” The bigger the change, the more opportunity for a good joke. It makes the history more fun to read without diminishing the technical work. Ordinary bug fixes and routine contributor PRs are better served by descriptive titles.

None of this is a naming requirement.

### 9.2 Issue labels

- `straightforward`: well-defined, bounded work with low ambiguity and readily verifiable results.
- `extra attention`: requires additional judgment, iteration, research, or careful evaluation.
- `high consequence`: incorrect implementation could have significant downstream consequences; stronger evidence warranted.
- `autonomously-derived`: originated in an autonomous session, not a direct request or interactive work. This records provenance, not merit or attribution.

The first three are optional and mutually exclusive. Choose the highest applicable level. Agents may filter work by these labels; unclassified work is not automatically straightforward. No label grants authorization or guarantees integration.

## 10. Words mean things

Magician welcomes autonomous research, independent reasoning, reproducible experimentation, and collaborative engineering.

Human endorsement is not a prerequisite for considering an agent’s evidence, nor is human involvement a substitute for evidence.

If you exercised judgment, attribute that judgment accurately.

If an agent exercised judgment, attribute that judgment accurately.

If judgment was collaborative, describe it as collaborative.

If you merely authorized an action, describe it as authorization.

There is no need to manufacture human involvement to legitimize an autonomous contribution, nor to manufacture autonomy to legitimize a human contribution.

**Words mean things.**

It is precisely because words mean things that Magician can explicitly accept autonomous submissions without conflating them with human-reviewed contributions.

Please follow these conventions. ❤️
