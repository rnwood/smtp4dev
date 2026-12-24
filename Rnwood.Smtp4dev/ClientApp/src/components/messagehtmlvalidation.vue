<template>

    <div class="vfillpanel" v-loading="isPending || loadingHtml">

        <div v-if="message && !message.hasHtmlBody" class="fill nodetails centrecontents">
            <div>Message has no HTML body</div>
        </div>

        <template v-else-if="!isPending">
            <div v-if="validationCheck?.status === 'disabled'" class="fill nodetails centrecontents">
                <div>HTML validation is disabled</div>
            </div>
            <el-alert v-else-if="validationCheck?.status === 'failed'" type="error" title="HTML validation failed" show-icon :closable="false" />
            <el-alert v-else-if="validationCheck?.status === 'skipped'" type="info" title="HTML validation is unavailable for this message" show-icon :closable="false" />
            <el-table v-else class="fill table" stripe :data="warnings" empty-text="There are no warnings">
                <el-table-column prop="message" label="Message" width="200">
                    <template #default="scope">
                        <a target="_blank" :href="scope.row.ruleUrl">{{scope.row.message}}</a>
                    </template>
                </el-table-column>
                <el-table-column width="50" Label="Loc">
                    <template #default="scope">
                        {{scope.row.line}}:{{scope.row.column}}
                    </template>
                </el-table-column>
                <el-table-column prop="line" label="Source">
                    <template #default="scope">
                        <code style="display: block; white-space:pre; font-size: 9pt; height: 100%; width: 100%; overflow: auto;">
                            {{html.split("\n")[scope.row.line-1]}}{{"\n"}}
                            {{" ".repeat(Math.max(0, scope.row.column-2))}}{{"^".repeat(scope.row.size)}}
                        </code>
                    </template>
                </el-table-column>
            </el-table>
        </template>
    </div>

</template>
<script lang="ts">
    import { Component, Vue, Prop, Watch, toNative } from 'vue-facing-decorator'

    import MessagesController from "../ApiClient/MessagesController";
    import Message from "../ApiClient/Message";
    import type { MessageAnalysisDetails } from "../ApiClient/MessageAnalysis";
    import HubConnectionManager from "../ApiClient/HubConnectionManager";

    @Component
    class MessageHtmlValidation extends Vue {

        @Prop({ default: null })
        message: Message | null | undefined;

        @Prop({ default: null })
        analysis: MessageAnalysisDetails | null | undefined;

        @Prop({ default: null })
        connection: HubConnectionManager | null = null;

        loadingHtml = false;
        html = "";
        private htmlRequestId = 0;

        get validationCheck() {
            return this.analysis?.checks?.htmlValidation;
        }

        get isPending(): boolean {
            if (!this.analysis) {
                return true;
            }
            if (this.analysis.status === "pending" || this.analysis.status === "notAnalyzed") {
                return true;
            }
            return !this.validationCheck || this.validationCheck.status === "pending";
        }

        get warnings(): any[] {
            return this.validationCheck?.messages ?? [];
        }

        @Watch("message")
        async onMessageChanged() {
            await this.loadHtml();
        }

        created() {
            this.loadHtml();
        }

        async loadHtml() {
            this.html = "";
            if (!this.message?.hasHtmlBody) {
                return;
            }

            const requestId = ++this.htmlRequestId;
            this.loadingHtml = true;
            try {
                const html = await new MessagesController().getMessageHtml(this.message.id);
                if (requestId === this.htmlRequestId) {
                    this.html = html;
                }
            } catch (e) {
                console.warn("Failed to load message HTML for validation display:", e);
            } finally {
                if (requestId === this.htmlRequestId) {
                    this.loadingHtml = false;
                }
            }
        }
    }

    export default toNative(MessageHtmlValidation)
</script>
