package org.continueapp.bridge

const val CAPABILITY_CONTROL_ID = 0
const val CAPABILITY_FILE_TRANSFER_ID = 1
const val CAPABILITY_CLIPBOARD_ID = 2
const val CAPABILITY_NOTIFICATIONS_ID = 3

data class TrustedPeer(
    val fingerprint: String,
    val displayName: String,
    val pairedAt: Long,
)

/** Why a paired device isn't connecting: a one-line [title] and what to try, most likely first. */
data class ConnectionCheck(
    val connected: Boolean,
    val title: String,
    val steps: List<String>,
)

enum class Capability(val id: Int) {
    CONTROL(CAPABILITY_CONTROL_ID),
    FILE_TRANSFER(CAPABILITY_FILE_TRANSFER_ID),
    CLIPBOARD(CAPABILITY_CLIPBOARD_ID),
    NOTIFICATIONS(CAPABILITY_NOTIFICATIONS_ID),
    ;

    companion object {
        fun fromId(id: Int): Capability? = entries.firstOrNull { it.id == id }
    }
}

/** A file or text a paired device sent to this phone. */
sealed interface Received {
    /** Its saved history entry, if saving worked. */
    val historyId: Long?
    val peerFingerprint: String
    val peerName: String
}

/** A file waiting at [path] in the app's own storage. */
data class ReceivedFile(
    override val historyId: Long?,
    override val peerFingerprint: String,
    override val peerName: String,
    val path: String,
    val name: String,
    val size: Long,
) : Received

data class ReceivedText(
    override val historyId: Long?,
    override val peerFingerprint: String,
    override val peerName: String,
    val text: String,
) : Received

/** One of this phone's notifications, to show on connected computers. */
data class PhoneNotification(
    val id: String,
    val packageName: String,
    val appName: String,
    val title: String,
    val text: String,
    /** Unix time in milliseconds. */
    val postedAt: Long,
    val buttons: List<NotificationButton>,
)

data class NotificationButton(
    val id: String,
    val label: String,
    /** Whether it takes typed text, like a messaging app's Reply. */
    val isReply: Boolean,
)

/** What a computer did with one of this phone's notifications. */
sealed interface NotificationEvent {
    val notificationId: String

    data class Pressed(
        override val notificationId: String,
        val buttonId: String,
        val replyText: String,
    ) : NotificationEvent

    data class Dismissed(
        override val notificationId: String,
    ) : NotificationEvent
}

/** A saved send or receive. */
data class HistoryEntry(
    val id: Long,
    /** Unix time in milliseconds. */
    val at: Long,
    val received: Boolean,
    val isText: Boolean,
    /** The file name, or the text itself. */
    val label: String,
    val peerFingerprint: String,
    val peerName: String,
    val size: Long,
    val failed: Boolean,
    /** Where the file is on this phone, when known. */
    val location: String?,
)

/** Something a device set to Ask wants to send. */
data class PermissionQuestion(
    val id: Long,
    val peerFingerprint: String,
    val peerName: String,
    val capability: Capability?,
    /** The file name, for files. */
    val detail: String?,
    /** Unix time in milliseconds when the core declines it if nobody answers. */
    val expiresAt: Long,
)

enum class PermissionAnswer {
    /** Just this once. */
    ALLOW,

    /** This one, and everything of this kind from the device from now on. */
    ALWAYS_ALLOW,
    DECLINE,
}

/** Grant strings as the Rust core reads and writes them. */
enum class PermissionGrant(val rawValue: String) {
    ALLOW("Allow"),
    ALLOW_ONCE("AllowOnce"),
    ASK("Ask"),
    DENY("Deny"),
    ;

    companion object {
        fun fromRaw(raw: String): PermissionGrant {
            return entries.firstOrNull { it.rawValue.equals(raw, ignoreCase = true) } ?: ASK
        }
    }
}

sealed class ContinueException(
    message: String,
    cause: Throwable? = null,
) : Exception(message, cause) {
    class InternalErrorException(message: String) : ContinueException(message)

    class InvalidQrException(message: String) : ContinueException(message)

    class PairingFailedException(message: String) : ContinueException(message)

    class DatabaseErrorException(message: String) : ContinueException(message)

    class NotInitializedException(message: String) : ContinueException(message)
}

/** A file on its way in. */
data class IncomingFile(
    val transferId: String,
    val peerName: String,
    val fileName: String,
    val received: Long,
    val total: Long,
)
