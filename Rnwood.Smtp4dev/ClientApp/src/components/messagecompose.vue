<template>
    <div style="display: flex; flex-direction: column; gap: 12px;">

        <el-tabs v-if="!replyToMessage" v-model="sendMode">
            <el-tab-pane label="Compose" name="compose" />
            <el-tab-pane label="Send EML file" name="eml" />
        </el-tabs>

        <!-- Compose mode -->
        <template v-if="sendMode === 'compose'">
            <el-form size="small">
                <el-form-item label="From">
                    <el-input v-if="fromChoices.length <= 1" v-model="from" />
                    <el-select v-if="fromChoices.length > 1" filterable allow-create v-model="from">
                        <el-option v-for="fromChoice in fromChoices"
                                   :key="fromChoice"
                                   :label="fromChoice"
                                   :value="fromChoice" />
                    </el-select>
                </el-form-item>
                <el-form-item label="To">
                    <el-input v-model="to" />
                </el-form-item>
                <el-form-item label="CC">
                    <el-input v-model="cc" />
                </el-form-item>
                <el-form-item>
                    <el-checkbox v-model="deliverToAll">Deliver to all recipients</el-checkbox>
                </el-form-item>
                <el-form-item label="BCC" v-if="deliverToAll">
                    <el-input v-model="bcc" />
                </el-form-item>


                <el-form-item label="Subject">
                    <el-input v-model="subject" />
                </el-form-item>

                <el-form-item label="Attachments">
                    <el-upload
                        ref="upload"
                        v-model:file-list="attachments"
                        :auto-upload="false"
                        multiple
                        :on-remove="handleRemove"
                        :on-change="handleChange">
                        <el-button type="primary" size="small">Choose Files</el-button>
                    </el-upload>
                </el-form-item>
            </el-form>

            <quillEditor style="height: 50vh" ref="editor"  content-type="html"></quillEditor>
        </template>

        <!-- Send EML file mode -->
        <template v-if="sendMode === 'eml'">
            <el-form size="small">
                <el-form-item label="EML file">
                    <el-upload
                        ref="emlUpload"
                        v-model:file-list="emlFiles"
                        :auto-upload="false"
                        :limit="1"
                        accept=".eml,message/rfc822"
                        :on-exceed="handleEmlExceed">
                        <el-button type="primary" size="small">Choose EML file</el-button>
                    </el-upload>
                </el-form-item>
                <el-form-item label="From override">
                    <el-input v-model="emlFrom" placeholder="Leave empty to use From header in EML" />
                </el-form-item>
                <el-form-item label="To override">
                    <el-input v-model="emlTo" placeholder="Leave empty to use To header in EML" />
                </el-form-item>
                <el-form-item>
                    <el-checkbox v-model="deliverToAll">Deliver to all recipients</el-checkbox>
                </el-form-item>
            </el-form>
        </template>

        <div style="display: flex; justify-content: end;">
            <el-button @click="send" type="primary" :loading="sendInProgress">Send</el-button>
            <el-button @click="close">Cancel</el-button>
        </div>
    </div>
</template>

<script lang="ts">
    import { Component, Vue, Prop, Watch, toNative, Emit } from 'vue-facing-decorator'
    import { QuillEditor } from '@vueup/vue-quill';
    import '@vueup/vue-quill/dist/vue-quill.snow.css'
    import Message from '../ApiClient/Message';
    import MessagesController from '../ApiClient/MessagesController';
    import { ElNotification } from 'element-plus';
    import type { UploadFile, UploadInstance, UploadUserFile } from 'element-plus';

    @Component({ components: { quillEditor: QuillEditor } })
    class MessageCompose extends Vue {

        from = "";
        to = "";
        cc = "";
        bcc = "";
        deliverToAll = false;
        subject = "";
        sendInProgress = false;
        fromChoices: string[] = [];
        attachments: UploadUserFile[] = [];

        sendMode: 'compose' | 'eml' = 'compose';
        emlFiles: UploadUserFile[] = [];
        emlFrom = "";
        emlTo = "";

        @Prop({ default: null })
        replyToMessage: Message | null = null;

        @Prop
        replyAll = false;

        mounted() {
            this.onReplyToMessageChanged();
        }

        @Emit("closed")
        async close() {
        }

        handleRemove(file: UploadFile) {
            // File removal is handled automatically by el-upload
        }

        handleChange(file: UploadFile) {
            // File change is handled automatically by el-upload
        }

        handleEmlExceed(files: File[]) {
            const upload = this.$refs.emlUpload as UploadInstance;
            upload.clearFiles();
            if (files.length > 0) {
                upload.handleStart(files[0]);
            }
        }

        async send() {
            try {
                this.sendInProgress = true

                if (this.sendMode === 'eml') {
                    if (this.emlFiles.length === 0 || !this.emlFiles[0].raw) {
                        ElNotification.error({ title: "Send Failed", message: "Please select an EML file." });
                        return;
                    }
                    const file = this.emlFiles[0].raw as File;
                    const arrayBuffer = await file.arrayBuffer();
                    await new MessagesController().sendRaw(
                        arrayBuffer,
                        this.emlFrom || undefined,
                        this.emlTo || undefined,
                        this.deliverToAll
                    );
                } else {
                    const body = (this.$refs.editor as any).getHTML();

                    // Convert UploadUserFile to File objects
                    const files: File[] = this.attachments
                        .filter(f => f.raw)
                        .map(f => f.raw as File);

                    if (this.replyToMessage) {
                        await new MessagesController().reply(this.replyToMessage?.id, this.from, this.to, this.cc, this.bcc, this.deliverToAll, this.subject, body, files);
                    } else {
                        await new MessagesController().send(this.from, this.to, this.cc, this.bcc, this.deliverToAll, this.subject, body, files);
                    }
                }
                
                ElNotification.success({ title: "Message sent" });


                this.close();
            } catch (e: any) {
                ElNotification.error({
                    title: "Send Failed",
                    message: e.message,
                });
            } finally {
                this.sendInProgress = false;
            }
        }

        @Watch("replyToMessage")
        @Watch("replyAll")
        async onReplyToMessageChanged() {

            let body="";

            if (this.replyToMessage) {
                this.sendMode = "compose";

                this.subject = "Re: " + this.replyToMessage.subject;
                this.from = this.replyToMessage.deliveredTo[0];
                this.fromChoices = this.replyToMessage.deliveredTo;

                if (this.replyAll) {
                    this.cc = this.replyToMessage.cc.join(", ");
                    this.to = ((this.replyToMessage.headers.find(h => h.name.toLowerCase() === "reply-to")?.value ?? this.replyToMessage.from) + ", " + this.replyToMessage.to.join(","));
                } else {
                    this.cc = "";
                    this.to = this.replyToMessage.headers.find(h => h.name.toLowerCase() === "reply-to")?.value ?? this.replyToMessage.from;

                }

                this.bcc = "";


                let messageHtml: string;

                if (this.replyToMessage.hasHtmlBody) {
                    messageHtml = await new MessagesController().getMessageHtml(this.replyToMessage.id);
                } else {
                    const text = await new MessagesController().getMessagePlainText(this.replyToMessage.id);

                    const textArea = document.createElement("textarea");
                    textArea.innerText = text;
                    messageHtml = textArea.innerHTML.split("<br>").join("\n");
                }

                body = `<br/><br/>On ${this.replyToMessage.receivedDate} ${this.replyToMessage.from} wrote:<br/><br/><blockquote type="cite">${messageHtml}</blockquote>`;

            } else {
                this.subject =""
                this.from = "";
                this.fromChoices=[];
                this.to="";
                this.cc="";
                this.bcc="";
                body = "";
            }

            // Clear attachments when replying/composing new message
            this.attachments = [];

            (this.$refs.editor as any).setHTML('');
            (this.$refs.editor as any).pasteHTML(body, 'silent');
        }

    }




    export default toNative(MessageCompose);
</script>