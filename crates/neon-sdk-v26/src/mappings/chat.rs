use neon_jvm::Member;

pub(crate) const CHAT: ChatMappings = ChatMappings {
    hud: Member::new(
        "net.minecraft.client.gui.Gui",
        "hud",
        "Lnet/minecraft/client/gui/Hud;",
    ),
    get_chat: Member::new(
        "net.minecraft.client.gui.Hud",
        "getChat",
        "()Lnet/minecraft/client/gui/components/ChatComponent;",
    ),
    add_client_system_message: Member::new(
        "net.minecraft.client.gui.components.ChatComponent",
        "addClientSystemMessage",
        "(Lnet/minecraft/network/chat/Component;)V",
    ),
    literal: Member::new(
        "net.minecraft.network.chat.Component",
        "literal",
        "(Ljava/lang/String;)Lnet/minecraft/network/chat/MutableComponent;",
    ),
    get_string: Member::new(
        "net.minecraft.network.chat.Component",
        "getString",
        "()Ljava/lang/String;",
    ),
};

pub(crate) struct ChatMappings {
    pub(crate) hud: Member,
    pub(crate) get_chat: Member,
    pub(crate) add_client_system_message: Member,
    pub(crate) literal: Member,
    pub(crate) get_string: Member,
}
