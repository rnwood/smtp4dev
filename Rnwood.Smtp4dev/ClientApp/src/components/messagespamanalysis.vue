<template>
    <div class="vfillpanel fill">
        <div v-if="!message" class="fill nodetails centrecontents">
            <div>No message selected.</div>
        </div>
        <div v-else-if="message.spamScore == null" class="fill nodetails centrecontents">
            <div>
                <p>This message was not scored by the bundled Rspamd WebAssembly runtime.</p>
                <p>Enable Rspamd WebAssembly spam scoring in Settings and ensure the bundled runtime is present.</p>
            </div>
        </div>
        <div v-else class="spamreport pad">
            <el-alert :type="message.isSpam ? 'error' : 'success'"
                      :title="message.isSpam ? 'Rspamd classified this message as spam' : 'Rspamd classified this message as not spam'"
                      :closable="false"
                      show-icon />

            <el-descriptions :column="2" border class="spamsummary">
                <el-descriptions-item label="Score">{{ formatScore(message.spamScore) }}</el-descriptions-item>
                <el-descriptions-item label="Required score">{{ formatScore(message.spamThreshold) }}</el-descriptions-item>
                <el-descriptions-item label="Result">{{ message.isSpam ? "Spam" : "Not spam" }}</el-descriptions-item>
                <el-descriptions-item label="Rules triggered">{{ message.spamRules?.length ?? 0 }}</el-descriptions-item>
            </el-descriptions>

            <h3>Triggered rules</h3>
            <el-table :data="ruleRows" stripe empty-text="No rules were triggered">
                <el-table-column type="index" label="#" width="60" />
                <el-table-column prop="name" label="Rule" />
            </el-table>
        </div>
    </div>
</template>
<script lang="ts">
    import { Component, Prop, Vue, toNative } from "vue-facing-decorator";
    import Message from "../ApiClient/Message";

    @Component
    class MessageSpamAnalysis extends Vue {

        @Prop({ default: null })
        message: Message | null | undefined;

        get ruleRows(): { name: string }[] {
            return (this.message?.spamRules ?? []).map(name => ({ name }));
        }

        formatScore(value: number | null | undefined): string {
            return value == null ? "-" : value.toFixed(1);
        }
    }

    export default toNative(MessageSpamAnalysis);
</script>
<style scoped>
    .spamsummary {
        margin-top: 16px;
    }

    h3 {
        margin-top: 20px;
    }
</style>
