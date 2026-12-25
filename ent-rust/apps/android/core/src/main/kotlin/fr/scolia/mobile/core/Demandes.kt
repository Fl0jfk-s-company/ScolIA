package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Demandes à l'établissement (socle N1) : guichet, mes demandes, ma file, HSE et copies à décider ----------
// Sources : `ent-api/src/demandes.rs`, `ent-types/src/demandes.rs`. Version « quotidienne » : un membre du personnel dépose une
// demande simple au guichet, suit ses demandes et peut les annuler ; un traitant prend en charge dans sa file ; une direction
// décide des HSE (heures supplémentaires, comptées en quarts d'heure) et valide les tirages de copies. Le serveur juge tout (files
// dont on est membre, jamais sa propre demande, confidentialité). Les natures à formulaire dédié (HSE, copies, pièces, champs
// typés) et le détail du traitement restent sur le web. Lecture directe, aucune copie hors ligne.

@Serializable
data class NatureGuichet(
    val code: String,
    val libelle: String,
    @SerialName("mots_cles") val motsCles: List<String> = emptyList(),
    @SerialName("eleve_requis") val eleveRequis: Boolean = false,
    @SerialName("role_traitant") val roleTraitant: String? = null,
    @SerialName("message_accueil") val messageAccueil: String? = null,
    @SerialName("delai_traitement_jours") val delaiTraitementJours: Int = 0,
    /** Lien du formulaire dédié (web) : la nature ne se dépose pas depuis ici. */
    val formulaire: String? = null,
    /** Le serveur exige des informations typées pour cette nature : elle se dépose sur le web. */
    @SerialName("champs_obligatoires") val champsObligatoires: Boolean = false,
    val champs: List<ChampGuichet> = emptyList(),
)

/** Une information demandée par la démarche (liste fermée, date, oui/non…). */
@Serializable
data class ChampGuichet(val code: String, val genre: String, val obligatoire: Boolean = false, val options: List<String> = emptyList())

@Serializable
data class ValeurDepot(val type: String, val valeur: kotlinx.serialization.json.JsonElement)

@Serializable
data class ChampDepot(val champ: String, val valeur: ValeurDepot)

@Serializable
data class MessageDemande(
    val id: String,
    val le: String,
    val auteur: String,
    val interne: Boolean = false,
    val texte: String? = null,
)

@Serializable
data class DossierDemande(
    val id: String,
    val numero: String,
    val nature: String,
    val statut: String,
    val objet: String? = null,
    val texte: String? = null,
    val demandeur: String? = null,
    val messages: List<MessageDemande> = emptyList(),
    @SerialName("cote_service") val coteService: Boolean = false,
    @SerialName("peut_repondre") val peutRepondre: Boolean = false,
)

@Serializable
data class NouveauMessageBody(val texte: String, val interne: Boolean = false)

@Serializable
data class RaccourciGuichet(val code: String, val libelle: String, val lien: String)

@Serializable
data class GuichetDemandes(
    val natures: List<NatureGuichet> = emptyList(),
    val raccourcis: List<RaccourciGuichet> = emptyList(),
    @SerialName("signalement_grave") val signalementGrave: String = "",
    @SerialName("numeros_urgence") val numerosUrgence: List<String> = emptyList(),
)

@Serializable
data class DemandeGuichet(
    val id: String,
    val numero: String,
    @SerialName("nature_code") val natureCode: String,
    val statut: String,
    val issue: String? = null,
    val objet: String? = null,
    @SerialName("depose_le") val deposeLe: String? = null,
    @SerialName("clos_le") val closLe: String? = null,
    val version: Int = 0,
)

@Serializable
data class DemandeFile(
    val id: String,
    val numero: String,
    @SerialName("nature_code") val natureCode: String,
    val statut: String,
    val confidentialite: String = "C0",
    val urgence: String = "normale",
    val objet: String? = null,
    @SerialName("depose_le") val deposeLe: String? = null,
    val prise: Boolean = false,
    val version: Int = 0,
)

@Serializable
data class EtatDemande(val id: String, val numero: String, val statut: String, val version: Int = 0)

@Serializable
data class DepotDemandeBody(
    @SerialName("nature_code") val natureCode: String,
    val objet: String,
    val texte: String? = null,
    val valeurs: List<ChampDepot> = emptyList(),
    @SerialName("eleve_id") val eleveId: String? = null,
)

@Serializable
data class GesteDemandeBody(val version: Int)

@Serializable
data class LigneHse(
    @SerialName("demande_id") val demandeId: String,
    val numero: String,
    val statut: String,
    val motif: String,
    @SerialName("volume_demande_quarts") val volumeDemandeQuarts: Int,
    @SerialName("volume_accorde_quarts") val volumeAccordeQuarts: Int? = null,
    @SerialName("fait_quarts") val faitQuarts: Long = 0,
    @SerialName("transmis_quarts") val transmisQuarts: Long = 0,
    val decision: String? = null,
    @SerialName("periode_au") val periodeAu: String = "",
)

@Serializable
data class EnveloppeHse(
    val saisie: Boolean = false,
    @SerialName("total_quarts") val totalQuarts: Long = 0,
    @SerialName("engage_quarts") val engageQuarts: Long = 0,
    @SerialName("fait_quarts") val faitQuarts: Long = 0,
    @SerialName("restant_quarts") val restantQuarts: Long = 0,
)

@Serializable
data class DecisionHseBody(
    val decision: String,
    @SerialName("volume_quarts") val volumeQuarts: Int? = null,
    val motif: String? = null,
    @SerialName("confirmer_depassement") val confirmerDepassement: Boolean = false,
    @SerialName("motif_depassement") val motifDepassement: String? = null,
    val version: Int,
)

@Serializable
data class ResultatDecisionHse(
    val decision: String,
    @SerialName("volume_accorde_quarts") val volumeAccordeQuarts: Int = 0,
    @SerialName("seances_transmises") val seancesTransmises: Int = 0,
    @SerialName("depassement_enveloppe") val depassementEnveloppe: Boolean = false,
)

@Serializable
data class LigneCopies(
    @SerialName("demande_id") val demandeId: String,
    val numero: String,
    val etat: String,
    val format: String = "",
    val couleur: Boolean = false,
    @SerialName("recto_verso") val rectoVerso: Boolean = false,
    val agrafage: Boolean = false,
    @SerialName("copies_total") val copiesTotal: Int = 0,
    @SerialName("exemplaires_total") val exemplairesTotal: Int = 0,
    @SerialName("pour_le") val pourLe: String = "",
    @SerialName("avertissement_delai") val avertissementDelai: Boolean = false,
    @SerialName("demandeur_nom") val demandeurNom: String? = null,
    @SerialName("retrait_lieu") val retraitLieu: String? = null,
)

@Serializable
data class ValidationCopiesBody(val accepter: Boolean, val note: String? = null)

object Demandes {
    val MODULE = Module("DEMANDES", "Demandes", 165, "formulaire")

    /** Déposer ou traiter : le serveur juge la file, la nature et la confidentialité. */
    val DECLARATION: DeclarationModule = declarer(MODULE, 14) { c ->
        c.profil == Profil.PERSONNEL && (c.a("demandes.deposer") || c.a("demandes.traiter"))
    }

    const val MAX_OBJET = 140
    const val MAX_TEXTE = 2000

    fun libelleStatut(s: String) = when (s) {
        "brouillon" -> "Brouillon"
        "deposee" -> "Déposée"
        "prise" -> "Prise en charge"
        "en_attente_demandeur" -> "Une réponse de votre part est attendue"
        "en_attente_tiers" -> "En attente d'un tiers"
        "en_validation" -> "En validation"
        "traitee" -> "Traitée"
        "close" -> "Close"
        "rouverte" -> "Rouverte"
        "annulee" -> "Annulée"
        else -> s
    }

    fun titre(d: DemandeGuichet) = "${d.numero} · ${d.objet ?: "Sans objet"}"
    fun detail(d: DemandeGuichet): String = buildString {
        append(libelleStatut(d.statut))
        d.issue?.let { append(" · ").append(it.replace('_', ' ')) }
        d.deposeLe?.let { append(" · déposée le ").append(date(it)) }
    }

    /** `2027-03-08T10:15:00Z` → `08/03/2027` (date du serveur, sans fuseau : lecture simple). */
    fun date(iso: String): String {
        val m = Regex("""^(\d{4})-(\d{2})-(\d{2})""").find(iso) ?: return iso
        return "${m.groupValues[3]}/${m.groupValues[2]}/${m.groupValues[1]}"
    }

    private fun ouverte(s: String) = s !in listOf("traitee", "close", "annulee")

    /** À agir d'abord : celles qui attendent le demandeur, puis les ouvertes, puis les closes (ordre du serveur conservé). */
    fun ordonner(l: List<DemandeGuichet>): List<DemandeGuichet> =
        l.withIndex().sortedWith(compareBy({ rang(it.value.statut) }, { it.index })).map { it.value }

    private fun rang(s: String) = when {
        s == "en_attente_demandeur" -> 0
        ouverte(s) -> 1
        else -> 2
    }

    fun annulable(d: DemandeGuichet) = d.statut in listOf("brouillon", "deposee")

    /** Un champ que l'appli ne sait pas saisir n'est jamais obligatoire au guichet : tout le reste se dépose ici. */
    fun nomsDeposables(g: GuichetDemandes) = g.natures.filter { deposable(it) }
    fun surLeWeb(g: GuichetDemandes) = g.natures.filter { !deposable(it) }

    private fun deposable(n: NatureGuichet) =
        n.formulaire == null && !n.eleveRequis && (!n.champsObligatoires || n.champs.any { it.obligatoire })

    fun libelleChamp(code: String) = when (code) {
        "gravite" -> "Gravité"
        "date_constat", "constate_le" -> "Constaté le (AAAA-MM-JJ)"
        "lieu" -> "Lieu"
        "suggestions" -> "Suggestions"
        "signe" -> "Je signe cette fiche"
        "type_demande" -> "Type de demande"
        "type_attestation" -> "Type d'attestation"
        else -> enMots(code)
    }

    fun enMots(code: String) = code.replace('_', ' ').replaceFirstChar { it.uppercase() }

    /** La saisie d'un champ en valeur typée ; `null` si vide ou illisible. */
    fun valeur(c: ChampGuichet, saisie: String): ValeurDepot? {
        val t = saisie.trim()
        if (t.isEmpty()) return null
        fun chaine(type: String) = ValeurDepot(type, kotlinx.serialization.json.JsonPrimitive(t))
        return when (c.genre) {
            "entier" -> t.toLongOrNull()?.let { ValeurDepot("entier", kotlinx.serialization.json.JsonPrimitive(it)) }
            "date" -> if (Regex("""^\d{4}-\d{2}-\d{2}$""").matches(t)) chaine("date") else null
            "heure" -> if (Regex("""^\d{2}:\d{2}$""").matches(t)) ValeurDepot("heure", kotlinx.serialization.json.JsonPrimitive("$t:00")) else null
            "oui_non" -> ValeurDepot("bool", kotlinx.serialization.json.JsonPrimitive(t == "oui"))
            "liste" -> chaine("code")
            else -> chaine("texte")
        }
    }

    fun descriptionNature(n: NatureGuichet): String = buildString {
        n.messageAccueil?.takeIf { it.isNotBlank() }?.let { append(it).append(' ') }
        if (n.delaiTraitementJours > 0) append("Délai habituel : ${n.delaiTraitementJours} jour(s).")
    }.trim()

    fun corps(nature: NatureGuichet?, objet: String, texte: String, saisies: Map<String, String> = emptyMap()): DepotDemandeBody? {
        val o = objet.trim()
        val t = texte.trim()
        if (nature == null || !deposable(nature)) return null
        if (o.isEmpty() || o.length > MAX_OBJET || t.length > MAX_TEXTE) return null
        val valeurs = mutableListOf<ChampDepot>()
        for (c in nature.champs) {
            val s = saisies[c.code].orEmpty()
            val v = valeur(c, s)
            if (v == null) {
                if (c.obligatoire || s.isNotBlank()) return null
            } else valeurs.add(ChampDepot(c.code, v))
        }
        return DepotDemandeBody(nature.code, o, t.ifEmpty { null }, valeurs)
    }

    fun titreFile(d: DemandeFile) = "${d.numero} · ${d.objet ?: "Sans objet"}"
    fun detailFile(d: DemandeFile): String = buildString {
        append(libelleStatut(d.statut))
        if (d.urgence != "normale") append(" · ").append(if (d.urgence == "securite") "SÉCURITÉ" else "urgence haute")
        if (d.confidentialite != "C0") append(" · confidentiel")
        append(if (d.prise) " · prise en charge" else " · à prendre")
        d.deposeLe?.let { append(" · ").append(date(it)) }
    }

    fun prenable(d: DemandeFile) = !d.prise && d.statut in listOf("deposee", "rouverte")

    /** Sécurité d'abord, puis urgence haute, puis à prendre ; ordre du serveur conservé à égalité. */
    fun ordonnerFile(l: List<DemandeFile>): List<DemandeFile> =
        l.withIndex().sortedWith(compareBy({ rangFile(it.value) }, { it.index })).map { it.value }

    private fun rangFile(d: DemandeFile) = when {
        d.urgence == "securite" -> 0
        d.urgence == "haute" -> 1
        !d.prise -> 2
        else -> 3
    }

    fun questionAnnuler(d: DemandeGuichet) = "Annuler la demande ${d.numero} ?"
    fun questionPrendre(d: DemandeFile) = "Prendre en charge la demande ${d.numero} ?"

    const val MESSAGE_COUPURE = "La connexion a échoué : le geste n'est peut-être pas enregistré. Actualisez la liste avant de recommencer."
    const val AVERTISSEMENT_URGENCE = "En cas de danger immédiat, appelez les secours : ce guichet n'est pas surveillé en continu."

    fun intention(geste: String, id: String) = "demande-$geste:$id"
    fun intentionDepot(b: DepotDemandeBody) = "demande-depot:${b.natureCode}:${b.objet}"
}

/** Décisions sur les HSE et les tirages de copies (direction, responsables de validation). */
object DemandesAValider {
    val MODULE = Module("DEMANDES_A_VALIDER", "Demandes à valider", 166, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE, 14) { c ->
        c.profil == Profil.PERSONNEL && (c.a("demandes.hse.decider") || c.a("demandes.repro.valider"))
    }

    const val MAX_MOTIF = 300

    /** Motifs de refus ou d'accord partiel : les codes du serveur (jamais de texte libre). */
    val MOTIFS_DECISION = listOf(
        "budget" to "Budget",
        "pas_besoin" to "Pas de besoin",
        "hors_perimetre" to "Hors périmètre",
        "volume_excessif" to "Volume excessif",
        "autre" to "Autre",
    )

    fun libelleMotif(code: String) = MOTIFS_DECISION.firstOrNull { it.first == code }?.second ?: code

    /** 1 quart = 15 minutes : `6` → « 1 h 30 ». */
    fun duree(quarts: Long): String {
        val m = quarts * 15
        val h = m / 60
        val r = m % 60
        return when {
            h == 0L -> "$r min"
            r == 0L -> "$h h"
            else -> "$h h %02d".format(r)
        }
    }

    /** `1,5` ou `1.5` (heures) → 6 quarts ; `null` si illisible, nul ou pas multiple de 15 minutes. */
    fun quartsDepuisHeures(saisie: String): Int? {
        val t = saisie.trim().replace(',', '.')
        if (!Regex("""\d{1,3}(\.\d{1,2})?""").matches(t)) return null
        val q = Math.round(t.toDouble() * 4)
        if (q <= 0 || Math.abs(q / 4.0 - t.toDouble()) > 1e-9) return null
        return q.toInt()
    }

    fun titreHse(l: LigneHse) = "${l.numero} · ${libelleMotif(l.motif)}"
    fun detailHse(l: LigneHse): String = buildString {
        append("Demandé : ").append(duree(l.volumeDemandeQuarts.toLong()))
        l.volumeAccordeQuarts?.let { append(" · accordé : ").append(duree(it.toLong())) }
        if (l.faitQuarts > 0) append(" · fait : ").append(duree(l.faitQuarts))
        if (l.periodeAu.isNotEmpty()) append(" · jusqu'au ").append(Demandes.date(l.periodeAu))
    }

    fun resumeEnveloppe(e: EnveloppeHse): String =
        if (!e.saisie) "Aucune enveloppe saisie pour cette année."
        else "Enveloppe : ${duree(e.totalQuarts)} · engagé ${duree(e.engageQuarts)} · restant ${duree(e.restantQuarts)}"

    /** Le volume décidé (demandé, ou accordé en cas d'accord partiel) dépasse ce qui reste de l'enveloppe : confirmation et motif exigés. */
    fun depasse(l: LigneHse, e: EnveloppeHse?, volumeAccordeQuarts: Int? = null) =
        e != null && e.saisie && (volumeAccordeQuarts ?: l.volumeDemandeQuarts) > e.restantQuarts + (l.volumeAccordeQuarts ?: 0)

    /**
     * `motifCode` : un des codes de [MOTIFS_DECISION] (refus, accord partiel) ; `motifDepassement` : texte libre, seulement quand
     * l'enveloppe est dépassée. Le dépassement d'un accord partiel se calcule sur le volume accordé : `depasse` est donné par l'appelant.
     */
    fun decision(code: String, version: Int, motifCode: String?, volume: String, depasse: Boolean, volumeDemande: Int, motifDepassement: String = ""): DecisionHseBody? {
        val md = motifDepassement.trim()
        // Un refus n'engage aucune heure : il ne peut pas dépasser l'enveloppe.
        val dep = depasse && code != "refusee"
        if (md.length > MAX_MOTIF) return null
        if (dep && md.isEmpty()) return null
        val mdEnvoye = if (dep) md else null
        val codeOk = motifCode != null && MOTIFS_DECISION.any { it.first == motifCode }
        return when (code) {
            "accordee" -> DecisionHseBody("accordee", null, null, dep, mdEnvoye, version)
            "refusee" -> if (!codeOk) null else DecisionHseBody("refusee", null, motifCode, false, null, version)
            "accordee_partiellement" -> {
                val q = quartsDepuisHeures(volume) ?: return null
                if (!codeOk || q >= volumeDemande) null else DecisionHseBody("accordee_partiellement", q, motifCode, dep, mdEnvoye, version)
            }
            else -> null
        }
    }

    fun libelleEtatCopies(e: String) = when (e) {
        "a_valider" -> "À valider"
        "a_imprimer" -> "À imprimer"
        "en_impression" -> "En impression"
        "prete" -> "Prête"
        "refusee" -> "Refusée"
        "retiree" -> "Retirée"
        else -> e
    }

    fun titreCopies(l: LigneCopies) = "${l.numero}${l.demandeurNom?.let { " · $it" } ?: ""}"
    fun detailCopies(l: LigneCopies): String = buildString {
        append("${l.copiesTotal} copie(s) ${l.format}")
        append(if (l.couleur) " couleur" else " noir et blanc")
        if (l.rectoVerso) append(" · recto verso")
        if (l.agrafage) append(" · agrafé")
        if (l.pourLe.isNotEmpty()) append(" · pour le ").append(Demandes.date(l.pourLe))
        if (l.avertissementDelai) append(" · délai court")
    }

    /** Un refus de tirage s'accompagne d'une note (300 caractères au plus) ; pour une validation elle est facultative. */
    fun noteCopies(note: String, accepter: Boolean): Boolean = note.trim().length <= MAX_MOTIF && (accepter || note.isNotBlank())

    fun questionHse(l: LigneHse, libelle: String) = "$libelle la demande d'HSE ${l.numero} ?"
    fun questionCopies(l: LigneCopies, accepter: Boolean) = (if (accepter) "Valider" else "Refuser") + " le tirage ${l.numero} ?"

    const val MESSAGE_COUPURE = Demandes.MESSAGE_COUPURE
    const val SANS_DROIT = "Cette liste est réservée aux personnes qui décident des HSE ou valident les copies."

    fun intention(geste: String, id: String, motif: String = "") = "validation-$geste:$id:$motif"
}

private fun cheminDemande(id: String, suite: String) = "/demandes/${ApiClient.seg(id)}/$suite"

suspend fun ApiClient.guichetDemandes(): GuichetDemandes = get("/demandes/guichet", GuichetDemandes.serializer())
suspend fun ApiClient.mesDemandes(): List<DemandeGuichet> = get("/demandes/mes", ListSerializer(DemandeGuichet.serializer()))
suspend fun ApiClient.maFileDemandes(): List<DemandeFile> = get("/demandes/file", ListSerializer(DemandeFile.serializer()))
suspend fun ApiClient.demandeDetail(id: String): DemandeGuichet = get("/demandes/${ApiClient.seg(id)}", DemandeGuichet.serializer())

suspend fun ApiClient.dossierDemande(id: String): DossierDemande = get(cheminDemande(id, "dossier"), DossierDemande.serializer())

suspend fun ApiClient.ecrireDansDemande(id: String, texte: String, cle: String? = null) {
    post(
        cheminDemande(id, "messages"),
        json.encodeToString(NouveauMessageBody.serializer(), NouveauMessageBody(texte.trim())),
        kotlinx.serialization.json.JsonElement.serializer(),
        cle = cle,
    )
}

suspend fun ApiClient.deposerDemande(corps: DepotDemandeBody, cle: String? = null): EtatDemande =
    post("/demandes", json.encodeToString(DepotDemandeBody.serializer(), corps), EtatDemande.serializer(), cle = cle)

suspend fun ApiClient.annulerDemande(id: String, version: Int, cle: String? = null): EtatDemande =
    post(cheminDemande(id, "annuler"), json.encodeToString(GesteDemandeBody.serializer(), GesteDemandeBody(version)), EtatDemande.serializer(), cle = cle)

suspend fun ApiClient.prendreDemandeFile(id: String, version: Int, cle: String? = null): EtatDemande =
    post(cheminDemande(id, "prendre"), json.encodeToString(GesteDemandeBody.serializer(), GesteDemandeBody(version)), EtatDemande.serializer(), cle = cle)

suspend fun ApiClient.hseADecider(): List<LigneHse> = get("/demandes/hse/a-decider", ListSerializer(LigneHse.serializer()))
suspend fun ApiClient.enveloppeHse(): EnveloppeHse = get("/demandes/hse/enveloppe", EnveloppeHse.serializer())

suspend fun ApiClient.deciderHse(id: String, corps: DecisionHseBody, cle: String? = null): ResultatDecisionHse =
    post("/demandes/hse/${ApiClient.seg(id)}/decider", json.encodeToString(DecisionHseBody.serializer(), corps), ResultatDecisionHse.serializer(), cle = cle)

suspend fun ApiClient.copiesAValider(): List<LigneCopies> = get("/demandes/copies/a-valider", ListSerializer(LigneCopies.serializer()))

suspend fun ApiClient.validerCopies(id: String, accepter: Boolean, note: String?, cle: String? = null): EtatDemande =
    post(
        "/demandes/copies/${ApiClient.seg(id)}/valider",
        json.encodeToString(ValidationCopiesBody.serializer(), ValidationCopiesBody(accepter, note?.trim()?.ifEmpty { null })),
        EtatDemande.serializer(),
        cle = cle,
    )

/** Versions des demandes de « Ma file », lues avec la liste : on décide sur ce que la personne a sous les yeux (le serveur répond 409 si cela a changé). */
suspend fun ApiClient.versionsFileDemandes(): Map<String, Int> = maFileDemandes().associate { it.id to it.version }

const val VERSION_INTROUVABLE = "Cette demande n'est plus dans votre file : actualisez la liste avant de décider."
