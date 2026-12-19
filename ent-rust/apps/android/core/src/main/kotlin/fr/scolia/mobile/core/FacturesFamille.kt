package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Mes factures, côté famille (socle 24, espace famille) ----------
// Source : `ent-types/src/finances.rs` (`EspaceFamilleFinancesDto`), route `GET /finances/famille` : le serveur ne renvoie
// que les foyers dont la personne est **payeuse** (une famille séparée ne voit jamais l'autre foyer). **Lecture seule** :
// aucun paiement ni changement de mode de règlement depuis l'appli (ils restent sur le web) ; les reçus se lisent ici, l'attestation s'imprime sur le web. Aucun cache hors ligne
// (données financières).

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

@Serializable
data class CompteFamille(
    @SerialName("foyer_id") val foyerId: String = "",
    val foyer: String = "",
    @SerialName("mode_paiement") val modePaiement: String = "",
    @SerialName("solde_centimes") val soldeCentimes: Long = 0,
    @SerialName("credit_centimes") val creditCentimes: Long = 0,
    val factures: List<FactureFamille> = emptyList(),
    val echeances: List<EcheanceFamille> = emptyList(),
    val mandats: List<MandatFamille> = emptyList(),
)

/** Un encaissement du foyer (socle 25, P10) : montants seulement, jamais d'IBAN. */
@Serializable
data class PaiementFamille(
    val id: String = "",
    val date: String = "",
    @SerialName("facture_numero") val factureNumero: String = "",
    val libelle: String = "",
    val moyen: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
)

@Serializable
data class PaiementsFamille(
    @SerialName("foyer_id") val foyerId: String = "",
    val foyer: String = "",
    val du: String = "",
    val au: String = "",
    @SerialName("total_centimes") val totalCentimes: Long = 0,
    val paiements: List<PaiementFamille> = emptyList(),
)

@Serializable
data class EspaceFinancesFamille(val comptes: List<CompteFamille> = emptyList())

/** Logique d'écran pure (testée hors Android). Le serveur décide de tout ; l'appli affiche. */
object FacturesFamille {
    const val CHEMIN = "/finances/famille"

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

    /** Années scolaires « AAAA-AAAA » des pièces émises du compte, la plus récente d'abord, sans doublon. */
    fun anneesProposees(c: CompteFamille): List<String> {
        val ok = Regex("""(\d{4})-(\d{4})""")
        return c.factures.filter { it.statut != "brouillon" }.mapNotNull { it.anneeScolaire }
            .filter { a -> ok.matchEntire(a)?.let { it.groupValues[2].toInt() == it.groupValues[1].toInt() + 1 } == true }
            .distinct().sortedDescending()
    }

    /** Période d'une année scolaire : du 1er septembre au 31 août (`null` si l'année est mal formée). */
    fun periode(annee: String): Pair<String, String>? {
        val m = Regex("""(\d{4})-(\d{4})""").matchEntire(annee) ?: return null
        val (a, b) = m.destructured
        return if (b.toInt() == a.toInt() + 1) "$a-09-01" to "$b-08-31" else null
    }

    /** `GET /finances/famille/paiements?foyer_id=…&du=…&au=…` (le serveur refuse tout autre foyer que les siens). */
    fun cheminPaiements(foyerId: String, du: String, au: String): String =
        "/finances/famille/paiements?foyer_id=$foyerId&du=$du&au=$au"

    fun libelleMoyen(m: String): String = when (m) {
        "especes" -> "Espèces"
        "cheque" -> "Chèque"
        "virement" -> "Virement"
        "cb" -> "Carte bancaire"
        "prelevement" -> "Prélèvement"
        else -> "Autre moyen"
    }

    fun detailPaiement(p: PaiementFamille): String = "${libelleMoyen(p.moyen)} · ${p.libelle}"

    /** Phrase de solde : jamais un chiffre inventé ; un crédit est dit comme tel. */
    fun solde(c: CompteFamille): String = when {
        c.soldeCentimes > 0 -> "Reste à payer : ${euros(c.soldeCentimes)}"
        c.creditCentimes > 0 -> "Crédit en votre faveur : ${euros(c.creditCentimes)}"
        else -> "Compte à jour"
    }
}

/** `GET /finances/famille` : mes foyers payeurs, leurs factures, échéances et mandats. */
suspend fun ApiClient.financesFamille(): EspaceFinancesFamille =
    get(FacturesFamille.CHEMIN, EspaceFinancesFamille.serializer())

/** Paiements reçus d'un foyer sur une année scolaire (reçus, socle 25 P10). */
suspend fun ApiClient.paiementsFamille(foyerId: String, annee: String): PaiementsFamille {
    val (du, au) = FacturesFamille.periode(annee) ?: throw IllegalArgumentException("Année scolaire invalide")
    return get(FacturesFamille.cheminPaiements(foyerId, du, au), PaiementsFamille.serializer())
}

/** Mes factures (socle 24) : lecture seule, pour les familles. */
val MODULE_FACTURES = Module("FACTURES", "Mes factures", 198, "liste")

val DECLARATION_FACTURES = declarer(MODULE_FACTURES) { it.profil == Profil.FAMILLE }
