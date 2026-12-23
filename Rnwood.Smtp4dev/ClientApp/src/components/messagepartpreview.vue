<template>
    <div v-if="isPreviewable && contentUrl" class="messagepartpreview hfillpanel">
        <iframe :src="contentUrl" frameborder="0" class="fill" sandbox />
    </div>
    <div v-else class="fill nodetails centrecontents">
        <div>Not previewable.</div>
    </div>
</template>

<script lang="ts">
    import { Component, Prop, Vue, toNative } from 'vue-facing-decorator';
    import MessageEntitySummary from '../ApiClient/MessageEntitySummary';
    import Message from '../ApiClient/Message';
    import MessagesController from '../ApiClient/MessagesController';

    const previewableContentTypes = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/webp']);

    @Component({})
    class MessagePartPreview extends Vue {
    @Prop({ required: true })
    message!: Message;

    @Prop({ required: true })
    part!: MessageEntitySummary;

    get contentType(): string {
    const header = this.part.headers.find(h => h.name.toLowerCase() === 'content-type');
    return header ? header.value.split(';')[0].trim().toLowerCase() : '';
    }

    get isPreviewable(): boolean {
    // Keep in sync with the server-side inline allowlist: only passive raster images are previewed.
    return previewableContentTypes.has(this.contentType);
    }

    get contentUrl(): string | null {
    if (!this.isPreviewable) return null;
    return new MessagesController().getPartContent_url(this.message.id, this.part.id, false);
    }
    }

    export default toNative(MessagePartPreview);
</script>
