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
)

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

    const val MAX_OBJET = 200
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

    fun annulable(d: DemandeGuichet) = d.statut in listOf("brouillon", "deposee", "en_attente_demandeur")

    fun nomsDeposables(g: GuichetDemandes) = g.natures.filter { it.formulaire == null && !it.eleveRequis }
    fun surLeWeb(g: GuichetDemandes) = g.natures.filter { it.formulaire != null || it.eleveRequis }

    fun descriptionNature(n: NatureGuichet): String = buildString {
        n.messageAccueil?.takeIf { it.isNotBlank() }?.let { append(it).append(' ') }
        if (n.delaiTraitementJours > 0) append("Délai habituel : ${n.delaiTraitementJours} jour(s).")
    }.trim()

    fun corps(nature: NatureGuichet?, objet: String, texte: String): DepotDemandeBody? {
        val o = objet.trim()
        val t = texte.trim()
        if (nature == null || nature.formulaire != null || nature.eleveRequis) return null
        if (o.isEmpty() || o.length > MAX_OBJET || t.length > MAX_TEXTE) return null
        return DepotDemandeBody(nature.code, o, t.ifEmpty { null })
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

    const val MAX_MOTIF = 500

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

    fun titreHse(l: LigneHse) = "${l.numero} · ${l.motif}"
    fun detailHse(l: LigneHse): String = buildString {
        append("Demandé : ").append(duree(l.volumeDemandeQuarts.toLong()))
        l.volumeAccordeQuarts?.let { append(" · accordé : ").append(duree(it.toLong())) }
        if (l.faitQuarts > 0) append(" · fait : ").append(duree(l.faitQuarts))
        if (l.periodeAu.isNotEmpty()) append(" · jusqu'au ").append(Demandes.date(l.periodeAu))
    }

    fun resumeEnveloppe(e: EnveloppeHse): String =
        if (!e.saisie) "Aucune enveloppe saisie pour cette année."
        else "Enveloppe : ${duree(e.totalQuarts)} · engagé ${duree(e.engageQuarts)} · restant ${duree(e.restantQuarts)}"

    /** Le volume demandé dépasse ce qui reste de l'enveloppe : la décision exige une confirmation et un motif. */
    fun depasse(l: LigneHse, e: EnveloppeHse?) = e != null && e.saisie && l.volumeDemandeQuarts > e.restantQuarts

    fun decision(code: String, version: Int, motif: String, volume: String, depasse: Boolean, volumeDemande: Int): DecisionHseBody? {
        val m = motif.trim()
        if (m.length > MAX_MOTIF) return null
        if (depasse && m.isEmpty()) return null
        val md = if (depasse) m else null
        return when (code) {
            "accordee" -> DecisionHseBody("accordee", null, m.ifEmpty { null }, depasse, md, version)
            "refusee" -> if (m.isEmpty()) null else DecisionHseBody("refusee", null, m, false, null, version)
            "accordee_partiellement" -> {
                val q = quartsDepuisHeures(volume) ?: return null
                if (m.isEmpty() || q >= volumeDemande) null else DecisionHseBody("accordee_partiellement", q, m, depasse, md, version)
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

    fun motifCopies(m: String): Boolean = m.trim().length <= MAX_MOTIF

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

/** Version courante d'une demande, lue dans « Ma file » (le serveur la compare à l'écriture : 409 si elle a changé). */
suspend fun ApiClient.versionDemande(id: String): Int? = maFileDemandes().firstOrNull { it.id == id }?.version

const val VERSION_INTROUVABLE = "Cette demande n'est plus dans votre file : actualisez la liste avant de décider."
