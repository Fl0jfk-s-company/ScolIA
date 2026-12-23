package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.math.BigDecimal
import java.math.RoundingMode
import java.util.Base64

// ---------- Comptabilité (socle 48, lot CG6b) : notes de frais, photographier le ticket depuis le mobile (CG-M1) ----------
// Sources : `ent-api/src/comptabilite_notes_frais.rs`, `ent-types/src/comptabilite_notes_frais.rs`. Version « quotidienne » : un
// agent photographie son ticket, saisit une dépense, soumet sa note et suit son état ; un valideur (`achats.valider`) ouvre le
// justificatif, valide, refuse ou renvoie. Le serveur juge tout (droits, séparation des tâches, plafonds, antivirus du fichier).
// Les trajets au barème kilométrique, plusieurs dépenses par note, la comptabilisation et le règlement restent sur le web (D-003).
// Montants en centimes entiers. Lecture directe, aucune copie hors ligne.

@Serializable
data class NoteFrais(
    val id: String,
    val numero: String,
    val objet: String,
    /** `brouillon`, `soumise`, `a_completer`, `validee`, `refusee`, `comptabilisee`, `payee` ou `annulee`. */
    val etat: String,
    @SerialName("total_ttc_centimes") val totalTtcCentimes: Long = 0,
    @SerialName("nb_lignes") val nbLignes: Int = 0,
    @SerialName("etape_attendue") val etapeAttendue: String? = null,
    @SerialName("motif_decision") val motifDecision: String? = null,
)

@Serializable
data class LigneNoteFrais(
    val id: String,
    @SerialName("date_depense") val dateDepense: String,
    val nature: String,
    val libelle: String,
    @SerialName("montant_ttc_centimes") val montantTtcCentimes: Long = 0,
    @SerialName("justificatif_objet_id") val justificatifObjetId: String? = null,
)

@Serializable
data class DecisionNoteFrais(val etape: String = "", val decision: String = "", val motif: String? = null)

@Serializable
data class NoteFraisDetail(
    val note: NoteFrais,
    val lignes: List<LigneNoteFrais> = emptyList(),
    val decisions: List<DecisionNoteFrais> = emptyList(),
    val alertes: List<String> = emptyList(),
)

@Serializable
data class LigneNoteFraisBody(
    @SerialName("date_depense") val dateDepense: String,
    val nature: String,
    val libelle: String,
    @SerialName("montant_ttc_centimes") val montantTtcCentimes: Long,
    @SerialName("tva_bp") val tvaBp: Int = 0,
    @SerialName("justificatif_objet_id") val justificatifObjetId: String? = null,
)

@Serializable
data class CreerNoteFraisBody(val objet: String, val lignes: List<LigneNoteFraisBody>)

@Serializable
data class DeposerJustificatifBody(val nom: String, @SerialName("contenu_base64") val contenuBase64: String)

@Serializable
data class JustificatifDepose(
    @SerialName("objet_id") val objetId: String,
    val nom: String = "",
    val mime: String = "",
    @SerialName("taille_octets") val tailleOctets: Long = 0,
)

@Serializable
data class LienJustificatif(val url: String, @SerialName("expires_at") val expiresAt: Long = 0)

@Serializable
data class DecisionNoteFraisBody(val motif: String? = null)

object NotesFrais {
    val MODULE = Module("NOTES_FRAIS", "Notes de frais", 157, "liste")

    /** Agent (dépose) ou valideur (`achats.valider`, direction) : le serveur juge chaque geste. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("achats.demander") || c.a("achats.valider") || c.a("budget.voter"))
    }

    const val PREFIXE_CHEMINS = "/comptabilite/notes-frais"
    const val MAX_TEXTE = 500
    const val MAX_LIBELLE = 200

    /** Octets maximaux envoyés : le serveur refuse au-delà de 10 Mio (politique de fichiers), on garde de la marge. */
    const val MAX_OCTETS = 8 * 1024 * 1024
    const val COTE_MAX_PHOTO = 2000

    /** Natures de dépense connues du serveur (la nature kilométrique reste sur le web). */
    val NATURES: List<Pair<String, String>> = listOf(
        "repas" to "Repas",
        "transport" to "Transport",
        "hebergement" to "Hébergement",
        "peage_parking" to "Péage, parking",
        "fournitures" to "Fournitures",
        "autre" to "Autre",
    )

    /** `12,5` ou `12.50` → 1250 centimes ; `null` si illisible, nul, négatif ou à plus de deux décimales. */
    fun centimes(saisie: String): Long? {
        val t = saisie.trim().replace(',', '.').replace(" ", "")
        if (t.isEmpty() || !Regex("""\d{1,9}(\.\d{1,2})?""").matches(t)) return null
        return BigDecimal(t).setScale(2, RoundingMode.UNNECESSARY).movePointRight(2).longValueExact().takeIf { it > 0 }
    }

    /** `1250` → « 12,50 € ». */
    fun euros(centimes: Long): String {
        val a = Math.abs(centimes)
        return (if (centimes < 0) "-" else "") + "${a / 100},%02d €".format(a % 100)
    }

    /** Taux de TVA saisi en pour cent (`20`, `5,5`) → points de base ; `null` si illisible. Vide : 0. */
    fun tvaBp(saisie: String): Int? {
        val t = saisie.trim().replace(',', '.')
        if (t.isEmpty()) return 0
        if (!Regex("""\d{1,2}(\.\d{1,2})?""").matches(t)) return null
        return BigDecimal(t).movePointRight(2).setScale(0, RoundingMode.HALF_UP).toInt().takeIf { it <= 10_000 }
    }

    fun libelleEtat(e: String) = when (e) {
        "brouillon" -> "Brouillon"
        "soumise" -> "En attente de validation"
        "a_completer" -> "À compléter"
        "validee" -> "Validée"
        "refusee" -> "Refusée"
        "comptabilisee" -> "Comptabilisée"
        "payee" -> "Remboursée"
        "annulee" -> "Annulée"
        else -> e
    }

    fun libelleNature(n: String) = NATURES.firstOrNull { it.first == n }?.second ?: if (n == "kilometrique") "Trajet" else n

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    fun titre(n: NoteFrais) = "${n.numero} · ${n.objet}"

    fun detail(n: NoteFrais): String = buildString {
        append(libelleEtat(n.etat)).append(" · ").append(euros(n.totalTtcCentimes)).append(" TTC")
        if (n.etat == "soumise" && n.etapeAttendue == "direction") append(" · chez la direction")
    }

    fun ligne(l: LigneNoteFrais): String =
        "${jour(l.dateDepense)} · ${libelleNature(l.nature)} · ${l.libelle} · ${euros(l.montantTtcCentimes)}" +
            if (l.justificatifObjetId != null) " · justificatif joint" else " · justificatif manquant"

    /** À agir d'abord : à compléter, brouillons, puis le reste dans l'ordre du serveur (le plus récent d'abord). */
    fun ordonner(l: List<NoteFrais>): List<NoteFrais> =
        l.withIndex().sortedWith(compareBy({ rang(it.value.etat) }, { it.index })).map { it.value }

    private fun rang(e: String) = when (e) { "a_completer" -> 0; "brouillon" -> 1; "soumise" -> 2; else -> 3 }

    fun soumettable(n: NoteFrais) = n.etat == "brouillon" || n.etat == "a_completer"
    fun annulable(n: NoteFrais) = n.etat in listOf("brouillon", "a_completer", "soumise")
    fun decidable(n: NoteFrais) = n.etat == "soumise"

    /** Tous les justificatifs sont joints : sinon le serveur refuse la soumission (on le dit avant). */
    fun justificatifsComplets(d: NoteFraisDetail) = d.lignes.all { it.nature == "kilometrique" || it.justificatifObjetId != null }

    fun motifRecevable(m: String) = m.isNotBlank() && m.trim().length <= MAX_TEXTE

    /**
     * Note d'une dépense. `null` si la saisie est incohérente : le bouton reste alors inactif. Le justificatif (identifiant rendu par
     * le serveur au dépôt de la photo) est obligatoire ici : une dépense sans ticket ne se soumettrait pas.
     */
    fun corps(objet: String, date: String, nature: String, libelle: String, montantTtc: String, tva: String, justificatifId: String?, aujourdhui: String): CreerNoteFraisBody? {
        val o = objet.trim()
        val l = libelle.trim()
        val m = centimes(montantTtc)
        val t = tvaBp(tva)
        if (o.isEmpty() || o.length > MAX_LIBELLE || l.isEmpty() || l.length > MAX_LIBELLE) return null
        if (m == null || t == null || NATURES.none { it.first == nature }) return null
        if (!Regex("""\d{4}-\d{2}-\d{2}""").matches(date) || date > aujourdhui) return null
        if (justificatifId.isNullOrBlank()) return null
        return CreerNoteFraisBody(o, listOf(LigneNoteFraisBody(date, nature, l, m, t, justificatifId)))
    }

    /** Nom de fichier propre à l'envoi (le serveur n'en garde que la base, mais on n'envoie pas de chemin). */
    fun nomJustificatif(horodatage: String, extension: String) = "ticket-$horodatage.${extension.lowercase().filter { it.isLetterOrDigit() }.ifEmpty { "jpg" }}"

    /** Le fichier tient-il dans la limite d'envoi ? */
    fun envoyable(octets: Int) = octets in 1..MAX_OCTETS

    /** Dimensions après réduction : le grand côté ne dépasse pas [COTE_MAX_PHOTO] ; jamais d'agrandissement. */
    fun dimensionsReduites(largeur: Int, hauteur: Int): Pair<Int, Int> {
        val grand = maxOf(largeur, hauteur)
        if (grand <= COTE_MAX_PHOTO || largeur <= 0 || hauteur <= 0) return largeur to hauteur
        val f = COTE_MAX_PHOTO.toDouble() / grand
        return maxOf(1, Math.round(largeur * f).toInt()) to maxOf(1, Math.round(hauteur * f).toInt())
    }

    /** Adresse à ouvrir : le serveur peut rendre un chemin relatif à l'hôte de l'appli. */
    fun adresseAbsolue(base: String, url: String): String =
        if (url.startsWith("http://") || url.startsWith("https://")) url else base.trimEnd('/') + "/" + url.trimStart('/')

    fun questionSoumettre(n: NoteFrais) = "Soumettre la note ${n.numero} (${euros(n.totalTtcCentimes)} TTC) à validation ?"
    fun questionAnnuler(n: NoteFrais) = "Annuler la note ${n.numero} ?"
    fun questionValider(n: NoteFrais) = "Valider la note ${n.numero} (${euros(n.totalTtcCentimes)} TTC) ?"
    fun questionRefuser(n: NoteFrais) = "Refuser la note ${n.numero} ? L'agent est prévenu avec votre motif."
    fun questionRenvoyer(n: NoteFrais) = "Renvoyer la note ${n.numero} à l'agent pour la compléter ?"

    const val MESSAGE_COUPURE = "La connexion a échoué : le geste n'est peut-être pas enregistré. Actualisez la liste avant de recommencer."
    const val MESSAGE_PHOTO_ILLISIBLE = "Cette photo n'a pas pu être lue. Reprenez-la ou choisissez un autre fichier."
    const val MESSAGE_TROP_LOURD = "Ce fichier est trop lourd. Reprenez la photo ou choisissez un fichier plus léger."

    fun intention(geste: String, id: String, motif: String? = null) = "ndf-$geste:$id:${motif?.hashCode() ?: 0}"
    fun intentionCreer(b: CreerNoteFraisBody) = "ndf-creer:${b.objet}:${b.lignes.joinToString { "${it.libelle}/${it.montantTtcCentimes}/${it.justificatifObjetId}" }}"
    fun intentionDeposer(nom: String, taille: Int) = "ndf-justificatif:$nom:$taille"
}

private fun cheminNdf(id: String, suite: String) = "/comptabilite/notes-frais/${ApiClient.seg(id)}/$suite"

suspend fun ApiClient.notesFrais(portee: String): List<NoteFrais> =
    get("/comptabilite/notes-frais?portee=${ApiClient.q(portee)}", ListSerializer(NoteFrais.serializer()))

suspend fun ApiClient.noteFrais(id: String): NoteFraisDetail =
    get("/comptabilite/notes-frais/${ApiClient.seg(id)}", NoteFraisDetail.serializer())

suspend fun ApiClient.deposerJustificatif(nom: String, octets: ByteArray, cle: String? = null): JustificatifDepose =
    post(
        "/comptabilite/notes-frais/justificatifs",
        json.encodeToString(DeposerJustificatifBody.serializer(), DeposerJustificatifBody(nom, Base64.getEncoder().encodeToString(octets))),
        JustificatifDepose.serializer(),
        cle = cle,
    )

suspend fun ApiClient.creerNoteFrais(corps: CreerNoteFraisBody, cle: String? = null): NoteFraisDetail =
    post("/comptabilite/notes-frais", json.encodeToString(CreerNoteFraisBody.serializer(), corps), NoteFraisDetail.serializer(), cle = cle)

suspend fun ApiClient.soumettreNoteFrais(id: String, cle: String? = null): NoteFraisDetail =
    post(cheminNdf(id, "soumettre"), "{}", NoteFraisDetail.serializer(), cle = cle)

suspend fun ApiClient.validerNoteFrais(id: String, cle: String? = null): NoteFraisDetail =
    post(cheminNdf(id, "valider"), "{}", NoteFraisDetail.serializer(), cle = cle)

private suspend fun ApiClient.deciderNote(id: String, geste: String, motif: String, cle: String?): NoteFraisDetail =
    post(cheminNdf(id, geste), json.encodeToString(DecisionNoteFraisBody.serializer(), DecisionNoteFraisBody(motif.trim().ifEmpty { null })), NoteFraisDetail.serializer(), cle = cle)

suspend fun ApiClient.refuserNoteFrais(id: String, motif: String, cle: String? = null) = deciderNote(id, "refuser", motif, cle)
suspend fun ApiClient.renvoyerNoteFrais(id: String, motif: String, cle: String? = null) = deciderNote(id, "renvoyer", motif, cle)
suspend fun ApiClient.annulerNoteFrais(id: String, motif: String, cle: String? = null) = deciderNote(id, "annuler", motif, cle)

suspend fun ApiClient.lienJustificatif(noteId: String, ligneId: String): LienJustificatif =
    get("/comptabilite/notes-frais/${ApiClient.seg(noteId)}/lignes/${ApiClient.seg(ligneId)}/justificatif/lien", LienJustificatif.serializer())
