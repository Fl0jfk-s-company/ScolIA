package fr.scolia.mobile.core

import kotlinx.serialization.builtins.ListSerializer

// ---------- Écrire un nouveau message à l'établissement : famille et élève (miroir de `messagerie/nouveau.rs` du web) ----------
// Mêmes routes que le web : `GET /famille/enfants?pour=messagerie` puis `POST /messages/fils`. Le serveur choisit les
// destinataires (équipe autorisée à la messagerie) et juge à l'envoi ; l'appli n'en propose aucun. L'envoi est confirmé.

object MessagerieFamille {
    const val DESTINATAIRES = "L'équipe de l'établissement autorisée à la messagerie."
    const val SANS_ENFANT = "Votre compte n'est lié à aucun élève : contactez l'établissement."
    const val SANS_ELEVE = "Compte élève non lié : contactez l'établissement."

    /** Le personnel a son propre écran (« Écrire à une famille »). */
    fun peutEcrire(profil: Profil): Boolean = profil == Profil.FAMILLE || profil == Profil.ELEVE

    /** Même message pour la même personne concernée : même clé tant que l'issue est incertaine. */
    fun intention(c: NouveauFilBody) = "nouveau-message:${c.eleveId}:${c.sujet}\u001F${c.message}"

    fun libelleEnvoye(r: FilOuvert): String =
        "Votre message est envoyé." + if (r.remisePrevueLe != null) " Il sera remis à la fin de la plage calme." else ""
}

/** Les enfants à propos de qui écrire : aussi celui que seule la messagerie laisse ouvert. */
suspend fun ApiClient.enfantsMessagerie(): List<EnfantFamille> =
    get("/famille/enfants?pour=messagerie", ListSerializer(EnfantFamille.serializer()))

// ---------- Pièces jointes ----------

/** Comment afficher la pièce dans l'appli ; les quatre types que la messagerie accepte. */
enum class GenrePiece { PDF, IMAGE, TEXTE, AUTRE }

object PiecesMessage {
    const val ILLISIBLE = "Cette pièce jointe ne peut pas être affichée ici : ouvrez-la sur le site."
    const val INTROUVABLE = "Cette pièce jointe n'est plus disponible."

    fun genre(mime: String): GenrePiece = when (mime.trim().lowercase()) {
        "application/pdf" -> GenrePiece.PDF
        "image/jpeg", "image/png" -> GenrePiece.IMAGE
        "text/plain" -> GenrePiece.TEXTE
        else -> GenrePiece.AUTRE
    }

    fun taille(octets: Int): String = when {
        octets < 1024 -> "$octets o"
        octets < 1024 * 1024 -> "${(octets + 512) / 1024} Ko"
        else -> "${(octets + 512 * 1024) / (1024 * 1024)} Mo"
    }

    fun libelle(p: MsgPiece) = "${p.nom} (${taille(p.tailleOctets)})"
}

/** `GET /messages/pieces/{id}` : octets en mémoire, droits jugés par le serveur (404 neutre sinon), jamais en cache. */
suspend fun ApiClient.octetsPieceMessage(pieceId: String): ByteArray = getOctets("/messages/pieces/${ApiClient.seg(pieceId)}")
