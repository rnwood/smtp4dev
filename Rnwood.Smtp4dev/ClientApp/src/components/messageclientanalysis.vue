<template>

    <div class="vfillpanel" v-loading="isPending">

        <div v-if="message && !message.hasHtmlBody" class="fill nodetails centrecontents">
            <div>Message has no HTML body</div>
        </div>

        <template v-else-if="!isPending">
            <div v-if="compatibilityCheck?.status === 'disabled'" class="fill nodetails centrecontents">
                <div>HTML compatibility check is disabled</div>
            </div>
            <el-alert v-else-if="compatibilityCheck?.status === 'failed'" type="error" title="HTML compatibility check failed" show-icon :closable="false" />
            <el-alert v-else-if="compatibilityCheck?.status === 'skipped'" type="info" title="HTML compatibility checking is unavailable for this message" show-icon :closable="false" />
            <el-table v-else class="fill table" stripe :data="warnings" empty-text="There are no warnings">
                <el-table-column prop="feature" label="Feature" width="180">
                    <template #default="scope">
                        <span style="font-family: Courier New, Courier, monospace">{{scope.row.feature}}</span>
                    </template>
                </el-table-column>
                <el-table-column prop="type" label="Type" width="180">
                    <template #default="scope">
                        <a v-if="scope.row.url" target="_blank" :href="scope.row.url">{{scope.row.type}}</a>
                        <span v-if="!scope.row.url">{{scope.row.type}}</span>
                    </template>
                </el-table-column>
                <el-table-column prop="browser" label="Browsers">
                    <template #default="scope">
                        <div style="display: flex; flex-wrap: wrap; gap: 5px;">
                            <el-tag v-for="browser in scope.row.browsers" :type="scope.row.isError ? 'danger' : 'warning'" :key="browser">{{browser}}</el-tag>
                        </div>
                    </template>
                </el-table-column>
            </el-table>
        </template>
    </div>

</template>
<script lang="ts">
    import { Component, Prop, Vue, toNative } from "vue-facing-decorator";

    import Message from "../ApiClient/Message";
    import type { HtmlCompatibilityWarning, MessageAnalysisDetails } from "../ApiClient/MessageAnalysis";

    @Component
    class MessageClientAnalysis extends Vue {

        @Prop({ default: null })
        message: Message | null | undefined;

        @Prop({ default: null })
        analysis: MessageAnalysisDetails | null | undefined;

        get compatibilityCheck() {
            return this.analysis?.checks?.htmlCompatibility;
        }

        get isPending(): boolean {
            if (!this.analysis) {
                return true;
            }
            if (this.analysis.status === "pending" || this.analysis.status === "notAnalyzed") {
                return true;
            }
            return !this.compatibilityCheck || this.compatibilityCheck.status === "pending";
        }

        get warnings(): HtmlCompatibilityWarning[] {
            return this.compatibilityCheck?.warnings ?? [];
        }
    }

    export default toNative(MessageClientAnalysis)
</script>
