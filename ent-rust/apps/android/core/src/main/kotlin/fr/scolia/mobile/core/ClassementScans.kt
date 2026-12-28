package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.util.Base64

// ---------- Documents : classer des scans dans les dossiers d'élèves (socle 7, lot L5 D11) ----------
// Sources : écran web `web/crates/ent-web-app/src/modules/classement_scans/` (branche `claude/project-thread-9c11aq`, commit 4a9da7fd42,
// pas encore dans ENT) ; route **déjà dans ENT** : `POST /eleves/{id}/documents` (`ent-api/src/routes.rs`, `DeposerDocumentBody`,
// `DocumentMetaDto`). Droit `documents.deposer` jugé par le serveur élève par élève (portée, type réel du fichier, antivirus, taille).
// Le mobile ne fait que ranger : aucune lecture de pièce, aucune conservation, aucune élimination. L'élève est proposé d'après le nom
// du fichier, sur l'appareil ; la personne vérifie et confirme avant tout envoi. Un fichier n'est jamais gardé hors ligne.

/** `POST /eleves/{id}/documents` : même corps que l'écran web (confidentialité « standard »). */
@Serializable
data class DeposerPieceBody(
    val titre: String,
    val tiroir: String,
    val confidentialite: String,
    @SerialName("mime_type") val mimeType: String,
    @SerialName("contenu_base64") val contenuBase64: String,
)

/** Réponse du serveur (`DocumentMetaDto`) : métadonnées seulement, jamais le contenu. */
@Serializable
data class PieceRangee(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val titre: String,
    val tiroir: String,
    val confidentialite: String,
    val source: String = "",
    val code: String? = null,
    val accessible: Boolean = true,
    @SerialName("grant_etat") val grantEtat: String? = null,
)

object ClassementScans {
    val MODULE = Module("CLASSEMENT_SCANS", "Classer des scans", 218, "liste")

    /** Comme le web : le droit de déposer dans les dossiers ; le serveur juge élève par élève. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && c.a("documents.deposer")
    }

    /** Fichiers en attente à la fois, ceux déjà rangés ne comptent plus (le web en accepte 40 ; sur téléphone, une pile plus courte). */
    const val FICHIERS_MAX = 20

    /** Plafond serveur 10 Mio ; marge pour l'encodage base64 du corps. Au-delà, le dépôt se fait sur le web. */
    const val OCTETS_MAX = 7 * 1024 * 1024
    const val TITRE_MAX = 200
    const val CONFIDENTIALITE = "standard"
    const val TITRE_DEFAUT = "Pièce numérisée"
    val TYPES_ACCEPTES = listOf("application/pdf", "image/jpeg", "image/png")
    const val RAPPORT_DEPOSE = "Rangé"
    const val COUPURE = "La connexion a échoué : le dépôt n'est peut-être pas parti. Rouvrez le dossier de l'élève pour le vérifier avant de recommencer."

    /** Tiroirs acceptés par le serveur, dans l'ordre d'affichage (le serveur accepte aussi `sante`, non proposé ici). */
    val TIROIRS: List<Pair<String, String>> = listOf(
        "administratif" to "Administratif",
        "scolaire" to "Scolaire",
        "famille" to "Famille",
        "autre" to "Autre",
    )

    /** Mots en minuscules sans accents ; tout ce qui n'est pas une lettre sépare (même règle que le web). */
    fun mots(s: String): List<String> {
        val sb = StringBuilder()
        for (ch in java.text.Normalizer.normalize(s, java.text.Normalizer.Form.NFC).lowercase()) {
            sb.append(
                when (ch) {
                    'à', 'â', 'ä', 'á' -> 'a'
                    'é', 'è', 'ê', 'ë' -> 'e'
                    'î', 'ï', 'í' -> 'i'
                    'ô', 'ö', 'ó' -> 'o'
                    'ù', 'û', 'ü', 'ú' -> 'u'
                    'ç' -> 'c'
                    'ÿ' -> 'y'
                    'ñ' -> 'n'
                    else -> if (ch.isLetter()) ch else ' '
                },
            )
        }
        return sb.toString().split(' ').filter { it.isNotEmpty() }
    }

    private fun sansExtension(fichier: String): String = fichier.substringBeforeLast('.', fichier)

    /** Le seul élève dont tous les mots du nom et du prénom sont dans le nom du fichier ; deux candidats ou aucun : `null`. */
    fun proposer(fichier: String, eleves: List<EleveLigne>): EleveLigne? {
        val f = mots(sansExtension(fichier))
        val trouves = eleves.filter { e ->
            val n = mots(e.nom)
            val p = mots(e.prenom)
            n.isNotEmpty() && p.isNotEmpty() && (n + p).all { it in f }
        }
        return trouves.singleOrNull()
    }

    /** Mots du nom de fichier à chercher auprès du serveur (les plus longs d'abord, trois au plus) pour réunir les candidats. */
    fun termesDeRecherche(fichier: String): List<String> =
        mots(sansExtension(fichier)).filter { it.length >= 2 && !it.all(Char::isDigit) }.distinct().sortedByDescending { it.length }.take(3)

    /** Type du fichier d'après son extension, à défaut de type fourni par l'appareil ; `null` : non accepté. */
    fun typeMime(fichier: String, fourni: String?): String? {
        if (fourni != null && fourni in TYPES_ACCEPTES) return fourni
        return when (fichier.substringAfterLast('.', "").lowercase()) {
            "pdf" -> "application/pdf"
            "jpg", "jpeg" -> "image/jpeg"
            "png" -> "image/png"
            else -> null
        }
    }

    /** Première chose à corriger sur un fichier (`null` : prêt à ranger). */
    fun erreurFichier(type: String?, octets: Int): String? = when {
        type == null || type !in TYPES_ACCEPTES -> "Fichier non accepté (PDF, JPEG ou PNG)."
        octets <= 0 -> "Fichier vide."
        octets > OCTETS_MAX -> "Fichier trop lourd pour le téléphone : déposez-le depuis le web."
        else -> null
    }

    /** Lit au plus un octet de plus que le plafond : assez pour que [erreurFichier] refuse, sans charger un fichier énorme en mémoire. */
    fun lireBorne(flux: java.io.InputStream): ByteArray {
        val sortie = java.io.ByteArrayOutputStream()
        val tampon = ByteArray(64 * 1024)
        while (sortie.size() <= OCTETS_MAX) {
            val n = flux.read(tampon, 0, minOf(tampon.size, OCTETS_MAX + 1 - sortie.size()))
            if (n < 0) break
            sortie.write(tampon, 0, n)
        }
        return sortie.toByteArray()
    }

    /** « Pièce numérisée : assurance.pdf », borné à la longueur acceptée par le serveur. */
    fun titre(intitule: String, fichier: String): String {
        val base = intitule.trim().ifEmpty { TITRE_DEFAUT }
        return "$base : $fichier".take(TITRE_MAX)
    }

    fun corps(intitule: String, fichier: String, tiroir: String, type: String, octets: ByteArray) =
        DeposerPieceBody(titre(intitule, fichier), tiroir, CONFIDENTIALITE, type, Base64.getEncoder().encodeToString(octets))

    /** Sans l'élève choisi et confirmé, rien ne part. */
    fun etat(eleve: EleveLigne?, propose: Boolean, erreur: String?): String = when {
        erreur != null -> erreur
        eleve == null -> "Élève à choisir"
        propose -> "Proposé, à vérifier"
        else -> "Prêt à ranger"
    }

    fun nomComplet(e: EleveLigne) = "${e.prenom} ${e.nom}"

    /** « Ranger 3 scans ? » : ce que la confirmation annonce. */
    fun phraseConfirmation(n: Int) = if (n == 1) "Ranger ce scan dans le dossier de l'élève choisi ?" else "Ranger ces $n scans dans les dossiers des élèves choisis ?"

    fun phraseBilan(rangees: Int, refusees: Int): String {
        val a = when (rangees) {
            0 -> "Aucun scan rangé"
            1 -> "1 scan rangé"
            else -> "$rangees scans rangés"
        }
        return if (refusees == 0) "$a." else "$a, $refusees refusé(s) : la raison est indiquée sur chaque ligne."
    }

    /** Clé d'intention : même fichier, même élève, même contenu, même tiroir = une seule pièce, même si l'envoi est rejoué. */
    fun intention(eleveId: String, fichier: String, empreinte: Int, tiroir: String) = "scan-classer:$eleveId:$fichier:$empreinte:$tiroir"
}

// ---------- Appels ----------

suspend fun ApiClient.rangerScan(eleveId: String, corps: DeposerPieceBody, cle: String? = null): PieceRangee =
    post("/eleves/${ApiClient.seg(eleveId)}/documents", json.encodeToString(DeposerPieceBody.serializer(), corps), PieceRangee.serializer(), cle = cle)

/**
 * Élèves candidats pour un fichier : une recherche par mot du nom de fichier (la liste est celle de ma portée, le serveur juge),
 * réunies sans doublon. Une recherche refusée ou vide ne fait que retirer des candidats.
 */
suspend fun ApiClient.candidatsScan(fichier: String): List<EleveLigne> {
    val vus = LinkedHashMap<String, EleveLigne>()
    for (t in ClassementScans.termesDeRecherche(fichier)) {
        val l = try { listerEleves(t, 0, 50).eleves } catch (e: ErreurApi.Interdit) { emptyList() } catch (e: ErreurApi.Introuvable) { emptyList() }
        l.forEach { vus.putIfAbsent(it.id, it) }
    }
    return vus.values.toList()
}
