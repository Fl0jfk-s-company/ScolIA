package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Santé : « famille et remise » d'un élève présent à l'infirmerie (socle 34, lot S2b) ----------
// Sources : `ent-db/src/sante_s2b.rs` (`FamilleVue`, `AppelFamille`, `AccordMajeur`, `Presentation`, `Remise`) et
// `ent-api/src/sante_s2b.rs`. Le serveur décide de tout (personnes interdites jamais proposées, majeur, confidentiel).
// Données de santé : **jamais en cache hors ligne**, lues à chaque ouverture (chaque lecture est tracée).

@Serializable
data class JoignableSante(
    @SerialName("personne_id") val personneId: String,
    val nom: String,
    val relation: String = "",
    val titulaire: Boolean = false,
    val telephone: String? = null,
    @SerialName("telephone_2") val telephone2: String? = null,
    @SerialName("peut_recuperer") val peutRecuperer: Boolean = false,
)

/** Consigne rouge : nom seulement, aucun motif. */
@Serializable
data class InterditeSante(@SerialName("personne_id") val personneId: String, val nom: String)

@Serializable
data class AppelSante(
    @SerialName("personne_id") val personneId: String? = null,
    val resultat: String,
    @SerialName("appele_le") val appeleLe: String = "",
)

@Serializable
data class RemiseSante(
    val mode: String,
    @SerialName("personne_id") val personneId: String? = null,
    @SerialName("remis_le") val remisLe: String = "",
)

/** `GET /sante/mouvements/{id}/famille`. */
@Serializable
data class FamilleSante(
    @SerialName("mouvement_id") val mouvementId: String,
    @SerialName("eleve_id") val eleveId: String,
    val majeur: Boolean = false,
    @SerialName("interne_ce_soir") val interneCeSoir: Boolean = false,
    val confidentiel: Boolean = false,
    val joignables: List<JoignableSante> = emptyList(),
    val interdites: List<InterditeSante> = emptyList(),
    @SerialName("interdiction_non_nominative") val interdictionNonNominative: Boolean = false,
    val appels: List<AppelSante> = emptyList(),
    @SerialName("rappel_demande") val rappelDemande: Boolean = false,
    @SerialName("presentations_refusees") val presentationsRefusees: Long = 0,
    val remise: RemiseSante? = null,
    val consigne: String? = null,
)

@Serializable
data class AppelFamilleBody(
    @SerialName("personne_id") val personneId: String,
    val resultat: String,
    @SerialName("accord_majeur") val accordMajeur: Boolean = false,
)

@Serializable
data class AccordMajeurBody(@SerialName("accord_majeur") val accordMajeur: Boolean = false)

@Serializable
data class RemiseSanteBody(
    val mode: String,
    @SerialName("personne_id") val personneId: String? = null,
    @SerialName("piece_controlee") val pieceControlee: Boolean = false,
    val preuve: String? = null,
    @SerialName("accord_majeur") val accordMajeur: Boolean = false,
)

@Serializable
data class PresentationBody(@SerialName("personne_id") val personneId: String? = null, val cause: String)

@Serializable
data class PresentationRefuseeSante(val id: String, val consigne: String)

@Serializable
data class InformationSante(val nouvelle: Boolean)

/** Logique d'écran pure (testée hors Android). */
object FamilleRemise {
    val RESULTATS = listOf("joint", "messagerie", "sans_reponse", "numero_errone")

    fun libelleResultat(r: String): String = when (r) {
        "joint" -> "Joint"
        "messagerie" -> "Messagerie"
        "sans_reponse" -> "Sans réponse"
        "numero_errone" -> "Numéro erroné"
        "rappel_demande" -> "Rappel demandé"
        else -> r
    }

    fun libelleMode(m: String): String = when (m) {
        "famille" -> "Remis à la famille"
        "transport_famille" -> "Transport organisé par la famille"
        "majeur_seul" -> "Élève majeur : part seul"
        "internat" -> "Remis à l'internat"
        else -> m
    }

    fun accompagne(mode: String): Boolean = mode == "famille" || mode == "transport_famille"

    /** Appeler la famille : jamais pour un passage confidentiel ; pour un majeur, avec son accord. */
    fun contactPermis(f: FamilleSante, accordMajeur: Boolean): Boolean = !f.confidentiel && (!f.majeur || accordMajeur)

    /** Avis automatiques (rappel, information) : jamais pour un majeur ni un passage confidentiel. */
    fun avisPermis(f: FamilleSante): Boolean = !f.confidentiel && !f.majeur

    fun remisables(f: FamilleSante): List<JoignableSante> = f.joignables.filter { it.peutRecuperer }

    fun modes(f: FamilleSante): List<String> = buildList {
        if (remisables(f).isNotEmpty()) {
            add("famille")
            add("transport_famille")
        }
        if (f.majeur) add("majeur_seul")
        if (f.interneCeSoir) add("internat")
    }

    fun numeros(j: JoignableSante): List<String> = listOfNotNull(j.telephone, j.telephone2).filter { it.isNotBlank() }

    /** `null` : recevable. */
    fun erreurRemise(f: FamilleSante, mode: String, personneId: String?, piece: Boolean, accordMajeur: Boolean): String? = when {
        mode !in modes(f) -> "Mode de remise indisponible."
        !accompagne(mode) -> null
        remisables(f).none { it.personneId == personneId } -> "Choisissez la personne qui prend l'élève."
        !piece -> "Contrôlez la pièce d'identité avant la remise."
        f.majeur && !accordMajeur -> "Élève majeur : son accord est nécessaire."
        else -> null
    }

    /** Sur mobile, la preuve est « remis à » (pas de signature sur tablette). */
    fun corpsRemise(mode: String, personneId: String?, piece: Boolean, accordMajeur: Boolean): RemiseSanteBody =
        if (accompagne(mode)) RemiseSanteBody(mode, personneId, piece, "remis_a", accordMajeur) else RemiseSanteBody(mode)

    /** Une personne autorisée qui se présente sans pièce ; sinon le serveur calcule la cause. */
    fun presentation(j: JoignableSante): PresentationBody =
        PresentationBody(j.personneId, if (j.peutRecuperer) "piece_absente" else "non_autorisee")

    fun intentionAppel(mouvementId: String, c: AppelFamilleBody): String = "sante-appel-famille:$mouvementId\u001F${c.personneId}\u001F${c.resultat}"
    fun intentionRappel(mouvementId: String): String = "sante-rappel:$mouvementId"
    fun intentionInformation(mouvementId: String): String = "sante-information:$mouvementId"
    fun intentionRemise(mouvementId: String, c: RemiseSanteBody): String = "sante-remise:$mouvementId\u001F${c.mode}\u001F${c.personneId.orEmpty()}"
    fun intentionRefus(mouvementId: String, c: PresentationBody): String = "sante-refus:$mouvementId\u001F${c.personneId.orEmpty()}\u001F${c.cause}"
}

// ---------- Appels ----------

private fun cheminFamilleSante(mouvementId: String, suite: String) = "/sante/mouvements/${ApiClient.seg(mouvementId)}/$suite"

suspend fun ApiClient.familleSante(mouvementId: String): FamilleSante = get(cheminFamilleSante(mouvementId, "famille"), FamilleSante.serializer())

suspend fun ApiClient.noterAppelFamille(mouvementId: String, corps: AppelFamilleBody, cle: String? = null): FamilleSante =
    post(cheminFamilleSante(mouvementId, "famille/appels"), json.encodeToString(AppelFamilleBody.serializer(), corps), FamilleSante.serializer(), cle = cle)

suspend fun ApiClient.demanderRappelFamille(mouvementId: String, corps: AccordMajeurBody, cle: String? = null): FamilleSante =
    post(cheminFamilleSante(mouvementId, "famille/rappel"), json.encodeToString(AccordMajeurBody.serializer(), corps), FamilleSante.serializer(), cle = cle)

suspend fun ApiClient.informerFamille(mouvementId: String, corps: AccordMajeurBody, cle: String? = null): InformationSante =
    post(cheminFamilleSante(mouvementId, "famille/information"), json.encodeToString(AccordMajeurBody.serializer(), corps), InformationSante.serializer(), cle = cle)

suspend fun ApiClient.remettreEleveSante(mouvementId: String, corps: RemiseSanteBody, cle: String? = null): MouvementRendu =
    post(cheminFamilleSante(mouvementId, "remise"), json.encodeToString(RemiseSanteBody.serializer(), corps), MouvementRendu.serializer(), cle = cle)

suspend fun ApiClient.refuserPresentation(mouvementId: String, corps: PresentationBody, cle: String? = null): PresentationRefuseeSante =
    post(cheminFamilleSante(mouvementId, "remise/refus"), json.encodeToString(PresentationBody.serializer(), corps), PresentationRefuseeSante.serializer(), cle = cle)
