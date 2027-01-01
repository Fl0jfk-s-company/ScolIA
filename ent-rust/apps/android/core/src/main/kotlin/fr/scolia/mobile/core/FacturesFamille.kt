package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.Serializable

// ---------- Mes factures, côté famille (socle 24, espace famille) ----------
// Source : `ent-types/src/finances.rs` (`EspaceFamilleFinancesDto`), route `GET /finances/famille` : le serveur ne renvoie
// que les foyers dont la personne est **payeuse** (une famille séparée ne voit jamais l'autre foyer). Aucun paiement ni
// changement de mode de règlement depuis l'appli (ils restent sur le web) ; seule écriture : l'accord pour déduire une
// avance. Aucun cache hors ligne (données financières).

@Serializable
data class FactureFamille(
    val id: String,
    val numero: String = "",
    @SerialName("type_piece") val typePiece: String = "facture",
    val statut: String = "emise",
    val libelle: String = "",
    @SerialName("annee_scolaire") val anneeScolaire: String? = null,
    @SerialName("total_centimes") val totalCentimes: Long = 0,
    @SerialName("regle_centimes") val regleCentimes: Long = 0,
    @SerialName("reste_centimes") val resteCentimes: Long = 0,
)

@Serializable
data class EcheanceBrute(
    val libelle: String = "",
    @SerialName("date_echeance") val dateEcheance: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    @SerialName("couvert_centimes") val couvertCentimes: Long = 0,
    val etat: String = "a_venir",
    val prelevement: String? = null,
)

@Serializable
data class EcheanceFamille(
    @SerialName("facture_numero") val factureNumero: String = "",
    val echeance: EcheanceBrute,
)

@Serializable
data class MandatFamille(
    val rum: String = "",
    @SerialName("iban_masque") val ibanMasque: String = "",
    val titulaire: String = "",
    val statut: String = "",
)

/** Année de cohabitation : solde lu dans la comptabilité, à la date indiquée. */
@Serializable
data class SoldeComptabilite(
    val payeur: String = "",
    val au: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
)

@Serializable
data class CompteFamille(
    val foyer: String = "",
    @SerialName("mode_paiement") val modePaiement: String = "",
    @SerialName("solde_centimes") val soldeCentimes: Long = 0,
    @SerialName("credit_centimes") val creditCentimes: Long = 0,
    val factures: List<FactureFamille> = emptyList(),
    val echeances: List<EcheanceFamille> = emptyList(),
    val mandats: List<MandatFamille> = emptyList(),
    @SerialName("soldes_comptabilite") val soldesComptabilite: List<SoldeComptabilite> = emptyList(),
    @SerialName("foyer_id") val foyerId: String = "",
)

@Serializable
data class EspaceFinancesFamille(
    val comptes: List<CompteFamille> = emptyList(),
    val releves: List<ReleveSimplifie> = emptyList(),
)

/** FAC-252 : combien payer, comment et qui appeler, en mots simples. */
@Serializable
data class ReleveSimplifie(
    @SerialName("foyer_id") val foyerId: String,
    @SerialName("du_centimes") val duCentimes: Long = 0,
    @SerialName("comment_payer") val commentPayer: String = "",
    val contact: String = "",
) {
    /** Les lignes à afficher sous le solde ; rien à dire sur le paiement quand rien n'est dû. */
    fun lignes(): List<String> = listOfNotNull(
        commentPayer.takeIf { duCentimes > 0 && it.isNotBlank() },
        contact.takeIf { it.isNotBlank() }?.let { "Une question ? $it" },
    )
}

/** `GET /finances/famille/accord-credit` : l'accord de chaque foyer pour déduire son avance d'une facture. */
@Serializable
data class AccordCredit(
    @SerialName("foyer_id") val foyerId: String,
    val foyer: String = "",
    val donne: Boolean = false,
    /** L'établissement demande cet accord ; sinon rien n'est proposé. */
    val demande: Boolean = false,
)

@Serializable
data class ChoixAccordCredit(@SerialName("foyer_id") val foyerId: String, val donne: Boolean)

/** Logique d'écran pure (testée hors Android). Le serveur décide de tout ; l'appli affiche. */
object FacturesFamille {
    const val CHEMIN = "/finances/famille"
    const val CHEMIN_ACCORD = "/finances/famille/accord-credit"
    const val MENTION_AVANCES = "Avec votre accord, une somme payée d'avance est déduite de vos prochaines factures."

    fun etatAccord(a: AccordCredit): String = "${a.foyer} : ${if (a.donne) "accord donné" else "pas d'accord"}"

    const val MENTION_WEB = "Le paiement et le choix du mode de règlement se font sur le web ; pour une question, contactez le secrétariat."

    /** `1 234,50 €` (espace insécable fine avant l'euro évitée : texte simple). */
    fun euros(centimes: Long): String {
        val signe = if (centimes < 0) "-" else ""
        val a = Math.abs(centimes)
        val entier = (a / 100).toString().reversed().chunked(3).joinToString(" ").reversed()
        return "$signe$entier,%02d €".format(a % 100)
    }

    fun libelleStatut(f: FactureFamille): String = when (f.typePiece to f.statut) {
        "avoir" to "emise" -> "Avoir émis"
        "avoir" to "soldee" -> "Avoir imputé"
        "facture" to "emise" -> "À régler"
        "facture" to "soldee" -> "Soldée"
        else -> "En préparation"
    }

    fun libelleEcheance(etat: String): String = when (etat) {
        "payee" -> "Payée"
        "en_retard" -> "En retard"
        else -> "À venir"
    }

    fun libellePrelevement(p: String?): String? = when (p) {
        "prevu" -> "Prélèvement prévu"
        "exporte" -> "Transmis à la banque"
        "execute" -> "Encaissé"
        "rejete" -> "Prélèvement rejeté"
        else -> null
    }

    /** `05/01/2026` depuis `2026-01-05` ; le texte brut si le format est inattendu. */
    fun date(iso: String): String = iso.split('-').takeIf { it.size == 3 }?.let { "${it[2]}/${it[1]}/${it[0]}" } ?: iso

    /** Les factures non brouillon seulement (une pièce en préparation n'est pas montrée), les plus récentes d'abord par numéro. */
    fun visibles(l: List<FactureFamille>): List<FactureFamille> =
        l.filter { it.statut != "brouillon" }.sortedByDescending { it.numero }

    fun detailFacture(f: FactureFamille): String = buildString {
        append(libelleStatut(f))
        if (f.typePiece == "facture") append(" · reste ${euros(f.resteCentimes)} sur ${euros(f.totalCentimes)}")
        else append(" · ${euros(f.totalCentimes)}")
    }

    fun detailEcheance(e: EcheanceFamille): String = buildList {
        add(libelleEcheance(e.echeance.etat))
        add("${euros(e.echeance.montantCentimes - e.echeance.couvertCentimes)} à régler")
        libellePrelevement(e.echeance.prelevement)?.let { add(it) }
    }.joinToString(" · ")

    /** Prochaines échéances non payées, par date, 5 au plus. */
    fun prochaines(c: CompteFamille): List<EcheanceFamille> =
        c.echeances.filter { it.echeance.etat != "payee" }.sortedBy { it.echeance.dateEcheance }.take(5)

    fun soldeComptabilite(s: SoldeComptabilite): String {
        val etat = when {
            s.montantCentimes == 0L -> "à jour"
            s.montantCentimes > 0 -> "reste à payer ${euros(s.montantCentimes)}"
            else -> "trop-perçu ${euros(-s.montantCentimes)}"
        }
        return "Selon la comptabilité au ${date(s.au)}, ${s.payeur} : $etat."
    }

    /** Phrase de solde : jamais un chiffre inventé ; un crédit est dit comme tel. */
    fun solde(c: CompteFamille): String = when {
        c.soldeCentimes > 0 -> "Reste à payer : ${euros(c.soldeCentimes)}"
        c.creditCentimes > 0 -> "Crédit en votre faveur : ${euros(c.creditCentimes)}"
        else -> "Compte à jour"
    }
}

/** La pièce en PDF ; le serveur refuse celle d'un autre foyer. */
suspend fun ApiClient.facturePdf(id: String): ByteArray = getOctets("/facturation/factures/${ApiClient.seg(id)}/pdf")

/** `GET /finances/famille` : mes foyers payeurs, leurs factures, échéances et mandats. */
suspend fun ApiClient.financesFamille(): EspaceFinancesFamille =
    get(FacturesFamille.CHEMIN, EspaceFinancesFamille.serializer())

suspend fun ApiClient.mesAccordsCredit(): List<AccordCredit> =
    get(FacturesFamille.CHEMIN_ACCORD, ListSerializer(AccordCredit.serializer()))

suspend fun ApiClient.choisirAccordCredit(choix: ChoixAccordCredit, cle: String? = null) {
    postSansReponse(FacturesFamille.CHEMIN_ACCORD, Json.encodeToString(ChoixAccordCredit.serializer(), choix), cle)
}

/** Mes factures (socle 24), pour les familles. */
val MODULE_FACTURES = Module("FACTURES", "Mes factures", 198, "liste")

val DECLARATION_FACTURES = declarer(MODULE_FACTURES) { it.profil == Profil.FAMILLE }
