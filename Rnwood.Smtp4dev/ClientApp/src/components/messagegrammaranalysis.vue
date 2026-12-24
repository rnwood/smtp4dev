<template>
    <div class="vfillpanel fill">
        <div v-if="!message" class="fill nodetails centrecontents">
            <div>No message selected.</div>
        </div>
        <div v-else class="grammarreport pad">
            <div v-if="isPending" class="fill nodetails centrecontents">
                <el-icon class="is-loading"><Loading /></el-icon>
                <span>Checking grammar...</span>
            </div>
            <el-alert v-else-if="grammarCheck?.status === 'failed'" type="error" title="Grammar check failed" show-icon :closable="false" />
            <el-alert v-else-if="grammarCheck?.status === 'disabled' || grammarCheck?.status === 'skipped'" type="info" title="Grammar checking is unavailable for this message" show-icon :closable="false" />
            <template v-else>
                <el-alert v-if="lints.length === 0" type="success" title="No grammar issues found" show-icon :closable="false" />
                <template v-else>
                    <el-alert :type="'warning'"
                              :title="`${lints.length} grammar issue${lints.length === 1 ? '' : 's'} found`"
                              show-icon
                              :closable="false" />
                    <el-table :data="lints" stripe class="grammartable" @row-click="onLintClick">
                        <el-table-column type="index" label="#" width="50" />
                        <el-table-column prop="kind" label="Type" width="120" />
                        <el-table-column prop="message" label="Issue" min-width="180" />
                        <el-table-column prop="problemText" label="Text" min-width="100" />
                        <el-table-column label="Suggestions" min-width="150">
                            <template #default="scope">
                                <span v-if="scope.row.suggestions.length === 0">-</span>
                                <el-tag v-for="(suggestion, index) in scope.row.suggestions"
                                        :key="index"
                                        size="small"
                                        class="suggestion-tag">
                                    {{ suggestion || "(remove)" }}
                                </el-tag>
                            </template>
                        </el-table-column>
                    </el-table>
                </template>
                <div class="grammar-note">
                    Grammar checked on the server with Harper WebAssembly. No message content leaves this machine.
                    Click an issue to highlight it in the message preview.
                </div>
            </template>
        </div>
    </div>
</template>
<script lang="ts">
    import { Component, Prop, Vue, Emit, toNative } from "vue-facing-decorator";
    import Message from "../ApiClient/Message";
    import type { MessageAnalysisDetails } from "../ApiClient/MessageAnalysis";

    interface GrammarLint {
        message: string;
        kind: string;
        problemText: string;
        suggestions: string[];
        start: number;
        end: number;
    }

    @Component
    class MessageGrammarAnalysis extends Vue {

        @Prop({ default: null })
        message: Message | null | undefined;

        @Prop({ default: null })
        analysis: MessageAnalysisDetails | null | undefined;

        get grammarCheck() {
            return this.analysis?.checks?.grammar;
        }

        get isPending(): boolean {
            if (!this.analysis) {
                return true;
            }
            if (this.analysis.status === "pending" || this.analysis.status === "notAnalyzed") {
                return true;
            }
            return !this.grammarCheck || this.grammarCheck.status === "pending";
        }

        get lints(): GrammarLint[] {
            return (this.grammarCheck?.lints ?? []) as GrammarLint[];
        }

        @Emit("show-issue")
        onLintClick(row: GrammarLint) {
            return row;
        }
    }

    export default toNative(MessageGrammarAnalysis);
</script>
<style scoped>
    .grammarreport {
        width: 100%;
        box-sizing: border-box;
    }

    .grammartable {
        margin-top: 16px;
        width: 100%;
    }

    .grammartable :deep(.el-table .cell) {
        white-space: normal;
        word-break: break-word;
    }

    .grammartable :deep(.el-table__row) {
        cursor: pointer;
    }

    .suggestion-tag {
        margin: 2px 4px 2px 0;
    }

    .grammar-note {
        margin-top: 16px;
        font-size: 12px;
        color: var(--el-text-color-secondary);
    }
</style>
