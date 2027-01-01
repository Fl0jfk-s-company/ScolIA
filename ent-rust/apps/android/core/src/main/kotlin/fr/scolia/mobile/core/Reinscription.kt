package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.ResolverStyle
import java.util.Base64

/**
 * Réinscription des familles (inscriptions, socle 3, lots I3 à I5) : le responsable connecté voit le dossier de
 * réinscription de chacun de ses enfants quand la campagne est ouverte, le **confirme** (avec le régime souhaité) ou
 * **annonce le départ** de l'enfant, chaque geste après confirmation, et **dépose les pièces** en les photographiant.
 * Le serveur décide de tout (autorité parentale, campagne ouverte, état du dossier) ; la préinscription publique, la
 * banque et le mandat restent sur le web (D-003). Aucune donnée gardée hors ligne (dossier d'élève). Miroir : `Reinscription.swift`.
 */
object Reinscription {
    val MODULE = Module("REINSCRIPTION", "Réinscription", 181, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val MOTIF_MAX = 1000
    const val ACTION_CONFIRMER = "confirmer"
    const val ACTION_DEPART = "annoncer_depart"
    const val ACTION_ANNULER_DEPART = "annuler_depart"

    const val MESSAGE_COUPURE = "Le geste n'est peut-être pas parti. Réessayez : il ne sera pas enregistré deux fois."

    /** Régimes proposés par l'établissement, dans l'ordre d'affichage (`null` : garder le régime actuel). */
    val REGIMES: List<Pair<String?, String>> = listOf(
        null to "Garder le régime actuel",
        "externe" to "Externe",
        "demi_pension" to "Demi-pensionnaire",
        "interne" to "Interne",
    )

    fun libelleRegime(code: String?): String = when (code) {
        "externe" -> "Externe"
        "demi_pension" -> "Demi-pensionnaire"
        "interne" -> "Interne"
        else -> "Non précisé"
    }

    fun libelleStatut(statut: String): String = when (statut) {
        "brouillon" -> "À confirmer"
        "deposee" -> "Confirmée, en cours d'examen"
        "en_instruction" -> "En cours d'instruction"
        "incomplet" -> "Incomplet"
        "liste_attente" -> "Liste d'attente"
        "admis" -> "Admis"
        "refuse" -> "Refusé"
        "validee" -> "Réinscription validée"
        "desistement", "non_reinscription_famille" -> "Départ annoncé"
        else -> "En cours"
    }

    fun peutConfirmer(d: DossierReinscription) = ACTION_CONFIRMER in d.actions

    /** Déjà confirmée : le geste restant ne change que le régime. */
    fun libelleConfirmer(d: DossierReinscription) = if (d.statut == "deposee") "Changer le régime" else "Confirmer la réinscription"

    fun peutAnnoncerDepart(d: DossierReinscription) = ACTION_DEPART in d.actions

    fun peutAnnulerDepart(d: DossierReinscription) = ACTION_ANNULER_DEPART in d.actions

    fun titre(d: DossierReinscription): String = listOf(d.eleve.prenom, d.eleve.nom).filter { it.isNotBlank() }.joinToString(" ")

    /** Campagne, état et référence : `Réinscription 2027-2028 · À confirmer · ADM-2026-0142`. */
    fun detail(d: DossierReinscription): String =
        listOfNotNull(d.campagneLibelle.takeIf { it.isNotBlank() }, libelleStatut(d.statut), d.reference.takeIf { it.isNotBlank() }).joinToString(" · ")

    /** `2026-10-05` → `05/10/2026` ; illisible : rendu tel quel. */
    fun jour(iso: String): String {
        val p = iso.take(10).split('-')
        return if (p.size == 3 && p.all { it.isNotEmpty() }) "${p[2]}/${p[1]}/${p[0]}" else iso
    }

    fun echeance(d: DossierReinscription): String? = d.echeanceFamille?.let { "À confirmer avant le ${jour(it)}" }

    /** Pièces encore attendues, en clair (le dépôt de pièces se fait sur le web). */
    fun piecesAttendues(d: DossierReinscription): List<String> =
        d.pieces.filter { it.obligatoire && (it.statut == "attendue" || it.statut == "refusee") }
            .map { p -> p.motifRefus?.takeIf { it.isNotBlank() }?.let { "${p.libelle} (refusée : $it)" } ?: p.libelle }

    /** Pages au plus pour une pièce (le serveur les assemble en un seul document). */
    const val PAGES_MAX = 10

    /** Taille maximale de l'envoi, avant encodage. */
    const val OCTETS_MAX = 20 * 1024 * 1024

    /** La famille peut déposer un fichier tant que la pièce n'est ni acceptée, ni dispensée, ni reprise. */
    fun aDeposer(p: PieceADeposer) = p.statut == "attendue" || p.statut == "refusee" || p.statut == "deposee"

    fun etatPiece(p: PieceADeposer): String = when (p.statut) {
        "attendue" -> "À fournir"
        "deposee" -> if (p.fichierEtat == "infectee" || p.fichierEtat == "rejetee") "Fichier illisible : envoyez-le à nouveau" else "Envoyée, en attente de vérification"
        "refusee" -> p.motifRefus?.takeIf { it.isNotBlank() }?.let { "Refusée : $it" } ?: "Refusée : envoyez-la à nouveau"
        "acceptee", "reprise" -> "Acceptée"
        "dispensee" -> "Non demandée"
        else -> "En cours"
    }

    /** Corps du dépôt ; `null` s'il n'y a aucune page, s'il y en a trop, ou si l'envoi est trop lourd. */
    fun corpsDepot(pages: List<ByteArray>): DepotFichiers? {
        if (pages.isEmpty() || pages.size > PAGES_MAX || pages.any { it.isEmpty() } || pages.sumOf { it.size.toLong() } > OCTETS_MAX) return null
        return DepotFichiers(pages.map { Base64.getEncoder().encodeToString(it) })
    }

    fun erreurPages(pages: List<ByteArray>): String? = when {
        pages.isEmpty() -> "Ajoutez au moins une page."
        pages.size > PAGES_MAX -> "$PAGES_MAX pages au plus."
        corpsDepot(pages) == null -> "Ces photos sont trop lourdes pour être envoyées ensemble."
        else -> null
    }

    fun confirmation(d: DossierReinscription, regime: String?): String {
        val r = regime?.let { " en régime « ${libelleRegime(it)} »" } ?: ""
        return "Confirmer la réinscription de ${titre(d)}$r ? L'établissement en sera informé."
    }

    fun confirmationDepart(d: DossierReinscription): String =
        "Annoncer que ${titre(d)} ne sera pas réinscrit(e) ? L'établissement en sera informé et le motif lui sera transmis."

    /** Motif nettoyé (espaces de bord retirés) ; `null` s'il est vide ou trop long. */
    fun motif(saisie: String): String? = saisie.trim().takeIf { it.isNotEmpty() && it.length <= MOTIF_MAX }

    fun erreurMotif(saisie: String): String? = when {
        saisie.isBlank() -> "Dites en quelques mots pourquoi."
        saisie.trim().length > MOTIF_MAX -> "$MOTIF_MAX caractères au plus."
        else -> null
    }

    private val FORMAT = DateTimeFormatter.ofPattern("dd/MM/uuuu").withResolverStyle(ResolverStyle.STRICT)

    /** Date de départ facultative, écrite `05/07/2027` : date ISO de la saisie, ou `null` si vide ou illisible (voir [dateValide]). */
    fun dateIso(saisie: String): String? = runCatching { LocalDate.parse(saisie.trim(), FORMAT).toString() }.getOrNull()

    /** Vide, ou une vraie date `jj/mm/aaaa`. */
    fun dateValide(saisie: String): Boolean = saisie.isBlank() || dateIso(saisie) != null

    fun erreurDate(saisie: String): String? = if (dateValide(saisie)) null else "Écrivez la date comme 05/07/2027, ou laissez vide."

    /** Corps de `POST .../depart` ; `null` si la saisie est invalide. */
    fun corpsDepart(motifSaisi: String, dateSaisie: String): CorpsDepart? {
        val m = motif(motifSaisi) ?: return null
        if (!dateValide(dateSaisie)) return null
        return CorpsDepart(m, if (dateSaisie.isBlank()) null else dateIso(dateSaisie))
    }

    fun intentionConfirmer(id: String, regime: String?) = "reinscription-confirmer:$id:${regime ?: "-"}"

    fun intentionDepart(c: CorpsDepart, id: String) = "reinscription-depart:$id:${c.dateDepart ?: "-"}|${c.motif}"

    fun resultatConfirme(d: DossierReinscription) = "Réinscription de ${titre(d)} confirmée."

    fun confirmationRetour(d: DossierReinscription) = "L'établissement sera prévenu que ${titre(d)} reste. La réinscription reste à confirmer."
    fun resultatRetour(d: DossierReinscription) = "Annonce de départ de ${titre(d)} annulée."
    fun resultatDepart(d: DossierReinscription) = "Départ de ${titre(d)} annoncé à l'établissement."
}

// ---------- Réinscription (inscriptions, socle 3) ----------
// Source : `ent-types/src/inscriptions.rs` (`DossierDto`, `ConfirmationReinscriptionBody`, `DepartBody`).

@Serializable
data class EleveReinscription(
    val nom: String = "",
    val prenom: String = "",
    @SerialName("regime_demande") val regimeDemande: String? = null,
)

@Serializable
data class PieceReinscription(
    val code: String = "",
    val libelle: String = "",
    val obligatoire: Boolean = false,
    val statut: String = "",
    @SerialName("motif_refus") val motifRefus: String? = null,
)

/** Une pièce demandée pour le dossier, avec l'état de ce qui a été envoyé. */
@Serializable
data class PieceADeposer(
    val code: String = "",
    val libelle: String = "",
    val consigne: String? = null,
    val statut: String = "",
    @SerialName("fichier_etat") val fichierEtat: String? = null,
    @SerialName("motif_refus") val motifRefus: String? = null,
)

@Serializable
data class DepotFichiers(val fichiers: List<String>)

@Serializable
data class DepotPieceInscription(val code: String = "", val statut: String = "")

@Serializable
data class FermetureReinscription(
    @SerialName("motif_public") val motifPublic: String = "",
    @SerialName("contact_urgence") val contactUrgence: String? = null,
)

/** Le dossier de réinscription d'un enfant, tel que le voit son responsable. */
@Serializable
data class DossierReinscription(
    val id: String,
    @SerialName("campagne_libelle") val campagneLibelle: String = "",
    val statut: String = "",
    val eleve: EleveReinscription = EleveReinscription(),
    val pieces: List<PieceReinscription> = emptyList(),
    @SerialName("decision_motif") val decisionMotif: String? = null,
    /** Gestes permis à ce lecteur : `confirmer`, `annoncer_depart`. */
    val actions: List<String> = emptyList(),
    val reference: String = "",
    @SerialName("echeance_famille") val echeanceFamille: String? = null,
    val fermeture: FermetureReinscription? = null,
)

@Serializable
data class CorpsConfirmation(val regime: String? = null)

@Serializable
data class CorpsDepart(val motif: String, @SerialName("date_depart") val dateDepart: String? = null)

/** Dossiers de réinscription ouverts pour mes enfants (responsable avec autorité parentale). */
suspend fun ApiClient.reinscriptions(): List<DossierReinscription> =
    get("/inscriptions/famille/reinscriptions", ListSerializer(DossierReinscription.serializer()))

/** Confirme la réinscription ; `regime` : `externe`, `demi_pension`, `interne` ou `null` (régime actuel). */
suspend fun ApiClient.confirmerReinscription(id: String, regime: String?, cle: String? = null): DossierReinscription =
    post(
        "/inscriptions/famille/reinscriptions/${ApiClient.seg(id)}/confirmer",
        json.encodeToString(CorpsConfirmation.serializer(), CorpsConfirmation(regime)),
        DossierReinscription.serializer(),
        cle = cle,
    )

/** Annonce que l'enfant ne sera pas réinscrit (motif obligatoire, date facultative). */
suspend fun ApiClient.annoncerDepart(id: String, corps: CorpsDepart, cle: String? = null): DossierReinscription =
    post(
        "/inscriptions/famille/reinscriptions/${ApiClient.seg(id)}/depart",
        json.encodeToString(CorpsDepart.serializer(), corps),
        DossierReinscription.serializer(),
        cle = cle,
    )

suspend fun ApiClient.annulerDepart(id: String, cle: String? = null) =
    postSansReponse("/inscriptions/famille/reinscriptions/${ApiClient.seg(id)}/depart/annuler", cle = cle)

suspend fun ApiClient.piecesReinscription(id: String): List<PieceADeposer> =
    get("/inscriptions/famille/reinscriptions/${ApiClient.seg(id)}/pieces", ListSerializer(PieceADeposer.serializer()))

/** Envoie les pages d'une pièce (photos ou PDF) ; un nouvel envoi remplace le précédent. */
suspend fun ApiClient.deposerPieceReinscription(id: String, code: String, corps: DepotFichiers, cle: String? = null): DepotPieceInscription =
    post(
        "/inscriptions/famille/reinscriptions/${ApiClient.seg(id)}/pieces/${ApiClient.seg(code)}/fichiers",
        json.encodeToString(DepotFichiers.serializer(), corps),
        DepotPieceInscription.serializer(),
        cle = cle,
    )
