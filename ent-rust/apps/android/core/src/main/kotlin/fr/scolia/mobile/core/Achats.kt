package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Achats : réception des commandes (socle 48, lot CG4 ; fiche CG-M1, tranche « réceptions ») ----------
// Sources : `ent-types/src/comptabilite_achats.rs` (`CommandeDto`, `CommandeDetailDto`, `EnregistrerReceptionBody`) et
// `ent-api/src/comptabilite_achats.rs`. Les demandes d'achat (créer, soumettre, valider) sont dans le module
// `DemandesAchat`. Ici : constater la réception d'une commande (« tout reçu conforme »). Le serveur décide de tout
// (droit `achats.receptionner`, écarts, alertes de surlivraison). Les écarts et livraisons partielles, la saisie des
// commandes, les factures et les paiements restent sur le web (D-003). Rien n'est gardé hors ligne.

@Serializable
data class CommandeAchat(
    val id: String,
    val numero: String,
    @SerialName("fournisseur_nom") val fournisseurNom: String = "",
    val objet: String,
    /** `emise`, `partielle`, `recue`, `close`, `annulee`. */
    val etat: String,
    @SerialName("date_livraison_prevue") val dateLivraisonPrevue: String? = null,
    @SerialName("lieu_livraison") val lieuLivraison: String? = null,
    @SerialName("total_ttc_centimes") val totalTtcCentimes: Long = 0,
)

@Serializable
data class LigneCommandeAchat(
    val id: String,
    val designation: String,
    val quantite: Int = 0,
    val unite: String = "",
    @SerialName("reste_a_recevoir") val resteARecevoir: Int = 0,
)

@Serializable
data class DetailCommandeAchat(
    val commande: CommandeAchat,
    val lignes: List<LigneCommandeAchat> = emptyList(),
)

@Serializable
data class ReceptionLigneAchatBody(
    @SerialName("commande_ligne_id") val commandeLigneId: String,
    @SerialName("quantite_conforme") val quantiteConforme: Int,
)

@Serializable
data class ReceptionAchatBody(
    @SerialName("date_reception") val dateReception: String,
    val commentaire: String? = null,
    val lignes: List<ReceptionLigneAchatBody>,
)

@Serializable
data class ResultatReceptionAchat(
    @SerialName("commande_etat") val commandeEtat: String = "",
    val alertes: List<String> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object Achats {
    const val PREFIXE_CHEMINS = "/comptabilite/achats/"

    val MODULE = Module("RECEPTIONS_ACHATS", "Réceptions", 182, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("achats.receptionner") }

    fun libelleEtat(e: String): String = when (e) {
        "emise" -> "Émise"
        "partielle" -> "Reçue en partie"
        "recue" -> "Reçue"
        "close" -> "Close"
        "annulee" -> "Annulée"
        else -> e
    }

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    fun receptionnable(c: CommandeAchat): Boolean = c.etat == "emise" || c.etat == "partielle"

    /** « Tout reçu conforme » : une ligne par ligne à recevoir, avec le reste ; rien si tout est reçu. */
    fun receptionComplete(d: DetailCommandeAchat, jour: String): ReceptionAchatBody? {
        val lignes = d.lignes.filter { it.resteARecevoir > 0 }.map { ReceptionLigneAchatBody(it.id, it.resteARecevoir) }
        return if (lignes.isEmpty()) null else ReceptionAchatBody(jour, null, lignes)
    }

    fun intention(verbe: String, id: String): String = "achats-$verbe:$id"
}

// ---------- Appels ----------

suspend fun ApiClient.commandesAchats(etat: String): List<CommandeAchat> =
    get("/comptabilite/achats/commandes?etat=${ApiClient.q(etat)}", ListSerializer(CommandeAchat.serializer()))

suspend fun ApiClient.detailCommandeAchat(id: String): DetailCommandeAchat =
    get("/comptabilite/achats/commandes/${ApiClient.seg(id)}", DetailCommandeAchat.serializer())

suspend fun ApiClient.recevoirCommandeAchat(id: String, corps: ReceptionAchatBody, cle: String? = null): ResultatReceptionAchat =
    post(
        "/comptabilite/achats/commandes/${ApiClient.seg(id)}/receptions",
        json.encodeToString(ReceptionAchatBody.serializer(), corps),
        ResultatReceptionAchat.serializer(),
        cle = cle,
    )
