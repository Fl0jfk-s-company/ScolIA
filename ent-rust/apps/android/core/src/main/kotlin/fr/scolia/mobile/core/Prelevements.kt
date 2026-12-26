package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonObject

// ---------- Prélèvements SEPA de la famille (socle 25, P2 mandats, P3a pré-notifications) ----------
// Sources : `ent-types/src/paiements_mandats.rs` et `paiements_prelevements.rs`, routes `ent-api/src/paiements_mandats.rs`
// et `paiements_prelevements.rs`. Le serveur décide tout (payeur seul, signature, droits). L'IBAN complet n'est jamais
// reçu : seul le masque l'est. Création d'un mandat, avenant, lots et créancier restent sur le web (D-003).


/** Prélèvements SEPA (socle 25, P2 et P3) : mes mandats, signature par passkey, annonces avant prélèvement. Famille seulement. */
val MODULE_PRELEVEMENTS = Module("PRELEVEMENTS", "Prélèvements", 111, "valide")

val declarationPrelevements = declarer(MODULE_PRELEVEMENTS) { it.profil == Profil.FAMILLE }

@Serializable
data class Mandat(
    val id: String,
    val rum: String = "",
    /** `en_attente_signature`, `en_attente_controle`, `actif`, `suspendu`, `revoke`, `caduc`, `remplace`. */
    val statut: String = "",
    /** `historique`, `electronique` ou `papier`. */
    val origine: String = "",
    val version: Int = 1,
    @SerialName("iban_masque") val ibanMasque: String = "",
    val titulaire: String = "",
    @SerialName("avenant_en_attente") val avenantEnAttente: Boolean = false,
    @SerialName("ne_sert_plus") val neSertPlus: Boolean = false,
    @SerialName("a_resigner") val aResigner: Boolean = false,
    val motif: String? = null,
    @SerialName("caduc_avis_le") val caducAvisLe: String? = null,
)

@Serializable
data class DefiMandat(
    @SerialName("defi_id") val defiId: String,
    val options: JsonObject,
    /** Texte exact de l'autorisation, lu avant de signer. */
    val texte: String = "",
    @SerialName("texte_sha256") val texteSha256: String = "",
)

@Serializable
data class SignerMandatBody(@SerialName("defi_id") val defiId: String, val credential: JsonObject)

@Serializable
data class EcheanceAnnoncee(
    @SerialName("facture_numero") val factureNumero: String = "",
    val libelle: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    @SerialName("date_prevue") val datePrevue: String = "",
)

@Serializable
data class Prenotification(
    val id: String,
    val foyer: String = "",
    val rum: String = "",
    /** `annuelle` ou `specifique`. */
    val nature: String = "",
    val echeances: List<EcheanceAnnoncee> = emptyList(),
    @SerialName("remise_prouvee_le") val remiseProuveeLe: String? = null,
    @SerialName("annulee_le") val annuleeLe: String? = null,
    /** `a_remettre`, `remise_prouvee`, `annulee`. */
    val statut: String = "",
)

/** Incident de prélèvement (socle 25, P4) : ce qui s'est passé, pourquoi, et la suite. Ni IBAN ni motif interne. */
@Serializable
data class IncidentPrelevement(
    val id: String,
    val numero: Long = 0,
    /** `reject`, `return`, `refund`, `reversal`, `revocation`. */
    @SerialName("type_rtransaction") val nature: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    @SerialName("date_reglement") val dateReglement: String = "",
    @SerialName("libelle_motif") val libelleMotif: String = "",
    val explication: String = "",
    /** `representation`, `paiement_manuel`, `echeance_rouverte`. */
    val suite: String = "",
    @SerialName("mandat_suspendu") val mandatSuspendu: Boolean = false,
)

/** Remboursement d'un crédit vu par la famille (socle 25, P7) : montant, mode, où en est la demande. */
@Serializable
data class RemboursementCredit(
    val id: String,
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    /** `virement` ou `cheque`. */
    val mode: String = "",
    /** `a_valider`, `attente_seconde_validation`, `valide`, `remis`, `execute`, `rejete`, `annule`. */
    val statut: String = "",
    @SerialName("execute_le") val executeLe: String? = null,
)

/** Crédit d'un foyer dont l'utilisateur est payeur (socle 25, P7). IBAN masqué ; jamais de motif interne. */
@Serializable
data class CreditFamille(
    val id: String,
    val foyer: String = "",
    @SerialName("libelle_origine") val libelleOrigine: String = "",
    @SerialName("reste_centimes") val resteCentimes: Long = 0,
    @SerialName("iban_masque") val ibanMasque: String? = null,
    val remboursements: List<RemboursementCredit> = emptyList(),
)

/** Mensualité d'un plan de paiement vu par la famille (socle 25, P6b). */
@Serializable
data class EcheancePlan(
    val rang: Int = 0,
    @SerialName("date_echeance") val dateEcheance: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    @SerialName("manquee_le") val manqueeLe: String? = null,
)

/** Plan de paiement d'un foyer dont l'utilisateur est payeur (socle 25, P6b). Lecture seule : la signature se fait sur le site web. */
@Serializable
data class PlanFamille(
    val id: String,
    val foyer: String = "",
    /** `demande`, `propose`, `actif`, `revocation_proposee`, `termine`, `revoque`, `refuse`. */
    val statut: String = "",
    @SerialName("total_centimes") val totalCentimes: Long = 0,
    @SerialName("nb_echeances") val nbEcheances: Int = 0,
    val echeances: List<EcheancePlan> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
object Prelevements {
    const val MESSAGE_COUPURE = "La connexion a échoué : la signature n'est peut-être pas enregistrée. Rouvrez l'écran pour vérifier avant de recommencer."

    fun libelleStatut(statut: String) = when (statut) {
        "en_attente_signature" -> "À signer"
        "en_attente_controle" -> "Papier en cours de contrôle"
        "actif" -> "Actif"
        "suspendu" -> "Suspendu"
        "revoke" -> "Révoqué"
        "caduc" -> "Caduc"
        "remplace" -> "Remplacé"
        else -> "Inconnu"
    }

    fun libelleOrigine(origine: String) = when (origine) {
        "electronique" -> "signé en ligne"
        "papier" -> "mandat papier"
        else -> "mandat historique, preuve non conservée"
    }

    /** Un mandat à signer (nouveau ou avenant) : la seule action possible sur mobile (la signature se fait par passkey). */
    fun asigner(m: Mandat) = m.statut == "en_attente_signature" || m.avenantEnAttente

    /** Mandats vivants : ni révoqués, ni caducs, ni remplacés. */
    fun vivants(l: List<Mandat>) = l.filter { it.statut !in setOf("revoke", "caduc", "remplace") }

    /** Pastille : mandats qui attendent une signature. */
    fun aSigner(l: List<Mandat>) = l.count { asigner(it) }

    /** `12 345,60 €` (espaces fines, comme le web). */
    fun euros(centimes: Long): String {
        val abs = Math.abs(centimes)
        val entier = (abs / 100).toString().reversed().chunked(3).joinToString(" ").reversed()
        return (if (centimes < 0) "-" else "") + "$entier,%02d €".format(abs % 100)
    }

    fun libelleNature(nature: String) = if (nature == "annuelle") "Annonce annuelle" else "Annonce spécifique"

    /** Annonces encore utiles : non annulées. */
    fun actives(l: List<Prenotification>) = l.filter { it.annuleeLe == null && it.statut != "annulee" }

    /** Total annoncé d'une annonce. */
    fun total(p: Prenotification) = p.echeances.sumOf { it.montantCentimes }

    /** Ligne lisible d'une échéance annoncée : « F-2027-014 — Scolarité : 400,00 € le 05/04/2027 ». */
    fun ligne(e: EcheanceAnnoncee, zone: java.time.ZoneId = java.time.ZoneId.systemDefault()): String {
        val jour = runCatching { java.time.LocalDate.parse(e.datePrevue).format(java.time.format.DateTimeFormatter.ofPattern("dd/MM/yyyy")) }.getOrDefault(e.datePrevue)
        return "${e.factureNumero} — ${e.libelle} : ${euros(e.montantCentimes)} le $jour"
    }

    fun libelleIncident(nature: String) = when (nature) {
        "reject" -> "Prélèvement rejeté"
        "return" -> "Prélèvement retourné"
        "refund" -> "Prélèvement remboursé"
        "reversal" -> "Prélèvement annulé par l'établissement"
        "revocation" -> "Prélèvement retiré avant le règlement"
        else -> "Incident de prélèvement"
    }

    fun libelleSuite(suite: String) = when (suite) {
        "representation" -> "L'échéance sera annoncée de nouveau."
        "paiement_manuel" -> "À régler par un autre moyen ; les prochaines échéances ne sont plus prélevées."
        "echeance_rouverte" -> "L'échéance est de nouveau à régler."
        else -> ""
    }

    /** Incidents qui demandent une action de la famille : à régler par un autre moyen. */
    fun aRegler(l: List<IncidentPrelevement>) = l.count { it.suite == "paiement_manuel" || it.suite == "echeance_rouverte" }

    /** Ce que la famille lit d'un remboursement : sans le vocabulaire interne (validation, seconde validation). */
    fun libelleRemboursement(statut: String) = when (statut) {
        "a_valider", "attente_seconde_validation" -> "Demande reçue, en cours de validation"
        "valide" -> "Validé, en cours d'envoi"
        "remis" -> "Envoyé à la banque, en attente d'exécution"
        "execute" -> "Effectué"
        "rejete" -> "Refusé par la banque : le montant est de nouveau disponible"
        "annule" -> "Annulé"
        else -> ""
    }

    /** Ce que la famille lit de l'état de son plan : sans le vocabulaire du recouvrement. */
    fun libellePlan(statut: String) = when (statut) {
        "demande" -> "Votre demande est en cours d'examen"
        "propose" -> "Un plan vous est proposé : lisez-le puis signez ou refusez sur le site web"
        "actif", "revocation_proposee" -> "Plan en cours : aucune relance pendant qu'il est respecté"
        "termine" -> "Plan soldé, merci"
        "revoque" -> "Plan terminé : contactez l'établissement"
        "refuse" -> "Plan refusé"
        else -> ""
    }

    /** Plans à afficher : ceux qui comptent encore pour la famille (ni refusés ni soldés). */
    fun plansVisibles(l: List<PlanFamille>) = l.filter { it.statut != "refuse" && it.statut != "termine" }

    /** Somme restant à la famille sur ses crédits. */
    fun totalCredits(l: List<CreditFamille>) = l.sumOf { it.resteCentimes }

    fun intentionSigner(id: String, defiId: String) = "mandat-signature:$id:$defiId"
}

// ---------- Appels ----------

suspend fun ApiClient.mesMandats(): List<Mandat> = get("/paiements/mandats", ListSerializer(Mandat.serializer()))

suspend fun ApiClient.mesPrenotifications(): List<Prenotification> =
    get("/paiements/prenotifications", ListSerializer(Prenotification.serializer()))

suspend fun ApiClient.defiMandat(id: String): DefiMandat =
    post("/paiements/mandats/${ApiClient.seg(id)}/signature/demarrage", "{}", DefiMandat.serializer())

/** `cle` : même clé pour la même signature tant que l'issue est incertaine (voir `ClesIntention`). */
suspend fun ApiClient.signerMandat(id: String, corps: SignerMandatBody, cle: String? = null): Mandat =
    post("/paiements/mandats/${ApiClient.seg(id)}/signature", json.encodeToString(SignerMandatBody.serializer(), corps), Mandat.serializer(), cle = cle)

suspend fun ApiClient.mesIncidentsPrelevement(): List<IncidentPrelevement> =
    get("/paiements/mes-incidents", ListSerializer(IncidentPrelevement.serializer()))

suspend fun ApiClient.mesCreditsFamille(): List<CreditFamille> =
    get("/paiements/mes-credits", ListSerializer(CreditFamille.serializer()))

suspend fun ApiClient.mesPlansPaiement(): List<PlanFamille> =
    get("/paiements/mes-plans", ListSerializer(PlanFamille.serializer()))
