<template>
    <div class="vfillpanel fill">
        <div v-if="!message" class="fill nodetails centrecontents">
            <div>No message selected.</div>
        </div>
        <div v-else class="grammarreport pad">
            <div v-if="loading" class="fill nodetails centrecontents">
                <el-icon class="is-loading"><Loading /></el-icon>
                <span>Checking grammar...</span>
            </div>
            <el-alert v-else-if="error" type="error" title="Grammar check failed" :description="error" show-icon :closable="false" />
            <el-alert v-else-if="status === 'unavailable'" type="info" title="Grammar checking is unavailable" :description="checkError || 'The bundled Harper WASI grammar runtime is not available.'" show-icon :closable="false" />
            <el-alert v-else-if="status === 'failed'" type="error" title="Grammar check failed" :description="checkError" show-icon :closable="false" />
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
    import { Component, Prop, Vue, Watch, Emit, toNative } from "vue-facing-decorator";
    import Message from "../ApiClient/Message";
    import MessagesController from "../ApiClient/MessagesController";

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

        loading = false;
        error: string | null = null;
        status = "complete";
        checkError: string | null = null;
        lints: GrammarLint[] = [];
        private requestId = 0;

        mounted() {
            this.load();
        }

        @Watch("message")
        onMessageChanged() {
            this.load();
        }

        @Emit("show-issue")
        onLintClick(row: GrammarLint) {
            return row;
        }

        async load() {
            const message = this.message;
            if (!message) {
                this.lints = [];
                this.error = null;
                this.status = "complete";
                this.checkError = null;
                return;
            }

            const requestId = ++this.requestId;
            this.loading = true;
            this.error = null;
            this.status = "complete";
            this.checkError = null;
            this.lints = [];

            try {
                const result = await new MessagesController().getMessageGrammar(message.id);
                if (requestId === this.requestId) {
                    this.status = result.status ?? "complete";
                    this.checkError = result.error ?? null;
                    this.lints = result.lints ?? [];
                }
            } catch (e: any) {
                if (requestId === this.requestId) {
                    this.error = e?.message ?? String(e);
                }
            } finally {
                if (requestId === this.requestId) {
                    this.loading = false;
                }
            }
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
