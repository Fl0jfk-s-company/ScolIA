package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Demander des copies (socle 44, reprographie) : déposer le fichier, choisir ses classes, suivre, retirer ----------
//
// Le serveur juge tout (droits, seuils, finitions, pages, effacement). La file d'impression et « prête » sont là pour
// les personnes désignées ; l'impression elle-même se fait sur l'ordinateur.

@Serializable
data class FichierCopiesEnvoi(val nom: String, @SerialName("contenu_base64") val contenuBase64: String)

@Serializable
data class FichierCopies(val id: String, val nom: String, val pages: Int = 0, val taille: Long = 0)

@Serializable
data class SiteCopies(
    @SerialName("site_id") val siteId: String,
    val libelle: String,
    @SerialName("seuil_copies") val seuilCopies: Int = 500,
    @SerialName("couleur_a_valider") val couleurAValider: Boolean = true,
)

@Serializable
data class CibleChoixCopies(
    @SerialName("classe_id") val classeId: String? = null,
    @SerialName("groupe_id") val groupeId: String? = null,
    val libelle: String,
    val effectif: Int = 0,
)

@Serializable
data class OptionsCopies(
    val sites: List<SiteCopies> = emptyList(),
    val cibles: List<CibleChoixCopies> = emptyList(),
    @SerialName("mes_sites") val mesSites: List<String> = emptyList(),
)

@Serializable
data class CibleCopiesEnvoi(
    @SerialName("classe_id") val classeId: String? = null,
    @SerialName("groupe_id") val groupeId: String? = null,
    val exemplaires: Int,
)

@Serializable
data class DepotCopiesEnvoi(
    @SerialName("site_id") val siteId: String,
    val objet: String,
    val fichiers: List<String>,
    val format: String = "a4",
    val couleur: Boolean = false,
    @SerialName("recto_verso") val rectoVerso: Boolean = true,
    val agrafage: Boolean = false,
    val cibles: List<CibleCopiesEnvoi> = emptyList(),
    val exemplaires: Int? = null,
    @SerialName("pour_le") val pourLe: String,
)

@Serializable
data class DepotCopiesResultat(
    val id: String,
    val numero: String,
    @SerialName("validation_requise") val validationRequise: Boolean = false,
    @SerialName("avertissement_delai") val avertissementDelai: Boolean = false,
)

@Serializable
data class DocumentCopies(val id: String, val nom: String, val pages: Int = 0, val efface: Boolean = false)

@Serializable
data class DetailCopies(
    @SerialName("demande_id") val demandeId: String,
    val numero: String,
    val objet: String? = null,
    val etat: String,
    val format: String = "",
    val couleur: Boolean = false,
    @SerialName("copies_total") val copiesTotal: Int = 0,
    @SerialName("pour_le") val pourLe: String = "",
    @SerialName("retrait_lieu") val retraitLieu: String? = null,
    val consigne: String? = null,
    val documents: List<DocumentCopies> = emptyList(),
    val gestes: List<String> = emptyList(),
)

object Copies {
    /** Une photo de téléphone ou un PDF courant ; au-delà, on envoie depuis le site. */
    const val TAILLE_MAX = 10 * 1024 * 1024
    const val MAX_OBJET = 140

    fun libelleEtat(e: String) = when (e) {
        "a_valider" -> "À valider"
        "a_imprimer" -> "À imprimer"
        "en_impression" -> "En impression"
        "prete" -> "Prête"
        "retiree" -> "Retirée"
        "refusee" -> "Refusée"
        "annulee" -> "Annulée"
        else -> "En cours"
    }

    fun titre(l: LigneCopies) = "${l.numero} · ${libelleEtat(l.etat)}"

    fun detail(l: LigneCopies) = buildString {
        append("${l.copiesTotal} copie(s) ${l.format.uppercase()}")
        append(if (l.couleur) " en couleur" else " en noir et blanc")
        if (l.pourLe.isNotEmpty()) append(" · pour le ${l.pourLe}")
        l.retraitLieu?.let { append(" · retrait : $it") }
    }

    fun refusFichier(nom: String, taille: Int): String? {
        val ext = nom.substringAfterLast('.', "").lowercase()
        return when {
            ext !in setOf("pdf", "jpg", "jpeg", "png") -> "PDF ou photo seulement. Enregistrez un document Word en PDF."
            taille > TAILLE_MAX -> "Ce fichier dépasse 10 Mo : envoyez-le depuis le site."
            else -> null
        }
    }

    /** Compose la demande, ou dit ce qui manque. */
    fun composer(
        siteId: String?,
        objet: String,
        fichiers: List<FichierCopies>,
        pourLe: String,
        cibles: List<CibleCopiesEnvoi>,
        exemplaires: String,
        couleur: Boolean,
        rectoVerso: Boolean,
        agrafage: Boolean,
    ): Result<DepotCopiesEnvoi> {
        fun non(m: String) = Result.failure<DepotCopiesEnvoi>(IllegalArgumentException(m))
        if (fichiers.isEmpty()) return non("Ajoutez au moins un fichier à imprimer.")
        if (siteId == null) return non("Aucun site n'est déclaré.")
        if (objet.isBlank()) return non("Donnez un titre à la demande.")
        if (!Regex("\\d{4}-\\d{2}-\\d{2}").matches(pourLe)) return non("Indiquez pour quel jour (AAAA-MM-JJ).")
        val n = if (cibles.isEmpty()) exemplaires.trim().toIntOrNull()?.takeIf { it >= 1 } ?: return non("Indiquez le nombre d'exemplaires.") else null
        return Result.success(
            DepotCopiesEnvoi(siteId, objet.trim().take(MAX_OBJET), fichiers.map { it.id }, "a4", couleur, rectoVerso, agrafage, cibles, n, pourLe),
        )
    }
}

private fun cheminCopies(id: String, suite: String) = "/demandes/copies/${ApiClient.seg(id)}/$suite"

suspend fun ApiClient.optionsCopies(): OptionsCopies = get("/demandes/copies/options", OptionsCopies.serializer())
suspend fun ApiClient.mesCopies(): List<LigneCopies> = get("/demandes/copies/mes", ListSerializer(LigneCopies.serializer()))
suspend fun ApiClient.fileCopies(): List<LigneCopies> = get("/demandes/copies/file", ListSerializer(LigneCopies.serializer()))
suspend fun ApiClient.detailCopies(id: String): DetailCopies = get("/demandes/copies/${ApiClient.seg(id)}", DetailCopies.serializer())

suspend fun ApiClient.deposerFichierCopies(nom: String, octets: ByteArray): FichierCopies =
    post(
        "/demandes/copies/fichiers",
        json.encodeToString(FichierCopiesEnvoi.serializer(), FichierCopiesEnvoi(nom, java.util.Base64.getEncoder().encodeToString(octets))),
        FichierCopies.serializer(),
    )

suspend fun ApiClient.demanderCopies(d: DepotCopiesEnvoi, cle: String? = null): DepotCopiesResultat =
    post("/demandes/copies", json.encodeToString(DepotCopiesEnvoi.serializer(), d), DepotCopiesResultat.serializer(), cle = cle)

suspend fun ApiClient.copiesRetiree(id: String, cle: String? = null) = envoyerSansReponse("POST", cheminCopies(id, "retiree"), null, cle)

suspend fun ApiClient.copiesAnnuler(id: String, cle: String? = null): EtatDemande =
    postSansCorps(cheminCopies(id, "annuler"), EtatDemande.serializer(), cle)

suspend fun ApiClient.copiesPrete(id: String, cle: String? = null): EtatDemande =
    post(cheminCopies(id, "prete"), "{}", EtatDemande.serializer(), cle = cle)
