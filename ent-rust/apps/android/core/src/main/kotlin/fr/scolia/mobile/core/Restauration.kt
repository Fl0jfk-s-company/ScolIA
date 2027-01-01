package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.DayOfWeek
import java.time.LocalDate

// ---------- Restauration (socle 40, lots R0 et R1 ; mobile : menus et droit au repas) ----------
// Sources : `GET /menus-cantine` (menus publiés seulement pour une famille ou un élève), `GET /repas/activites`,
// `GET /eleves/{id}/repas/droits` (R1, phrase fixe par jour), dispenses de R0 (`/eleves/{id}/repas/dispenses`).
// Le serveur décide de tout : heure limite (9 h 30 le jour même), horizon de 92 jours, cause codée, jamais de motif libre.
// Allergènes (lot R5, `GET /menus-cantine/allergenes`) : les 14 allergènes réglementaires déclarés par ligne de menu. Une
// ligne `declare = false` se lit « non renseigné », jamais « sans allergène ». Les consignes alimentaires d'un enfant
// (socle 34, santé) ne passent PAS par là : le mobile n'en affiche ni n'en devine aucune. Le filtre personnel d'une
// famille (« signaler les plats contenant du lait ») reste sur l'appareil et n'est jamais envoyé (R-RS17). Le champ
// libre « notes » du menu est montré tel que le cuisinier l'a publié.

@Serializable
data class ActiviteRepas(
    val id: String,
    val code: String = "",
    val libelle: String,
    val kind: String = "",
    val actif: Boolean = true,
)

/** Une ligne du calendrier des droits : `statut` vaut `du`, `non_du`, `hors_droit` ou `rien`. */
@Serializable
data class LigneDroitRepas(
    val jour: String,
    @SerialName("activite_id") val activiteId: String,
    val statut: String,
    val cause: String? = null,
    val causes: List<String> = emptyList(),
    val explication: String = "",
)

/** RES-122 : jours de repas d'un élève pour un service (lundi à dimanche) et demande de changement en attente. */
@Serializable
data class JoursRepasEleve(
    @SerialName("activite_id") val activiteId: String,
    val service: String,
    val ouverts: List<Boolean>,
    val jours: List<Boolean>,
    val demande: DemandeJoursRepas? = null,
)

@Serializable
data class DemandeJoursRepas(
    val id: String,
    val jours: List<Boolean>,
    @SerialName("a_partir_de") val aPartirDe: String,
)

@Serializable
data class DemandeJoursBody(
    @SerialName("activite_id") val activiteId: String,
    val jours: List<Boolean>,
    @SerialName("a_partir_de") val aPartirDe: String,
)

/** Une ligne du calendrier des repas (R4) : le serveur dit quels gestes sont encore possibles. */
@Serializable
data class JourRepas(
    val jour: String,
    @SerialName("activite_id") val activiteId: String,
    val service: String,
    val statut: String,
    val explication: String = "",
    @SerialName("peut_reserver") val peutReserver: Boolean = false,
    @SerialName("reservation_id") val reservationId: String? = null,
    @SerialName("peut_annuler_reservation") val peutAnnulerReservation: Boolean = false,
    @SerialName("peut_prevenir") val peutPrevenir: Boolean = false,
    @SerialName("dispense_id") val dispenseId: String? = null,
    @SerialName("peut_reprendre") val peutReprendre: Boolean = false,
    val limite: String? = null,
)

/** Un plat proposé au choix (R4). */
@Serializable
data class PlatAuChoix(val id: String, val libelle: String, val vegetarien: Boolean = false)

/** `GET /eleves/{id}/repas/choix` : un jour où l'élève mange et où plusieurs plats sont proposés. */
@Serializable
data class ChoixDuJour(
    val jour: String,
    @SerialName("activite_id") val activiteId: String,
    val service: String = "",
    val plats: List<PlatAuChoix> = emptyList(),
    val choisi: String? = null,
    val defaut: String,
    val limite: String,
    val modifiable: Boolean = false,
)

@Serializable
data class ChoisirPlatBody(
    @SerialName("activite_id") val activiteId: String,
    val jour: String,
    @SerialName("plat_id") val platId: String,
)

@Serializable
data class ResultatReservation(val jour: String, val reservee: Boolean, val motif: String? = null)

@Serializable
data class ReserverRepasBody(@SerialName("activite_id") val activiteId: String, val jours: List<String>)

@Serializable
data class DispenseRepas(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("activite_id") val activiteId: String,
    @SerialName("activite_label") val activiteLabel: String? = null,
    val jour: String,
    val cause: String = "autre",
    @SerialName("cause_libelle") val causeLibelle: String = "",
    val source: String = "",
    val annulee: Boolean = false,
)

@Serializable
data class PoserDispenseBody(
    @SerialName("activite_id") val activiteId: String,
    val jour: String,
    val cause: String,
)

/** Une ligne du menu et ses allergènes : `declare = false` veut dire « non renseigné ». */
@Serializable
data class AllergenesLigne(
    /** `entree`, `plat` ou `dessert`. */
    val ligne: String,
    val declare: Boolean = false,
    val presents: List<String> = emptyList(),
    val traces: List<String> = emptyList(),
)

/** `GET /menus-cantine/allergenes` : un élément par menu de la période. */
@Serializable
data class AllergenesMenu(
    @SerialName("menu_id") val menuId: String,
    val jour: String,
    val publie: Boolean = false,
    val lignes: List<AllergenesLigne> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object Restauration {
    val MODULE = Module("REPAS", "Repas", 186, "liste")

    /** Menus de la semaine avec allergènes, droit au repas de l'élève et dispenses (élève, ou enfant pour une famille). */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    /** Les 14 allergènes de l'annexe II du règlement (UE) 1169/2011, par code du serveur. */
    val ALLERGENES = listOf(
        "gluten", "crustaces", "oeufs", "poissons", "arachides", "soja", "lait", "fruits_a_coque",
        "celeri", "moutarde", "sesame", "sulfites", "lupin", "mollusques",
    )

    fun libelleAllergene(c: String): String = when (c) {
        "gluten" -> "Gluten"
        "crustaces" -> "Crustacés"
        "oeufs" -> "Œufs"
        "poissons" -> "Poissons"
        "arachides" -> "Arachides"
        "soja" -> "Soja"
        "lait" -> "Lait"
        "fruits_a_coque" -> "Fruits à coque"
        "celeri" -> "Céleri"
        "moutarde" -> "Moutarde"
        "sesame" -> "Sésame"
        "sulfites" -> "Sulfites"
        "lupin" -> "Lupin"
        "mollusques" -> "Mollusques"
        else -> c
    }

    fun libelleLigne(l: String): String = when (l) {
        "entree" -> "Entrée"
        "plat" -> "Plat"
        "dessert" -> "Dessert"
        else -> l
    }

    /** Texte d'une ligne : « non renseigné » n'est jamais lu comme « sans allergène ». */
    fun texteAllergenes(l: AllergenesLigne): String = when {
        !l.declare -> "Allergènes non renseignés"
        l.presents.isEmpty() && l.traces.isEmpty() -> "Aucun allergène déclaré"
        else -> listOfNotNull(
            l.presents.takeIf { it.isNotEmpty() }?.joinToString(", ") { libelleAllergene(it) }?.let { "Contient : $it" },
            l.traces.takeIf { it.isNotEmpty() }?.joinToString(", ") { libelleAllergene(it) }?.let { "Traces possibles : $it" },
        ).joinToString(" · ")
    }

    /** Allergènes du menu d'un jour (menu publié seulement). */
    fun allergenesDuJour(l: List<AllergenesMenu>, jour: LocalDate): AllergenesMenu? =
        l.firstOrNull { it.jour.take(10) == jour.toString() && it.publie }

    /**
     * Lignes à signaler pour le filtre personnel : une ligne qui contient ou peut contenir un allergène filtré, **et**
     * une ligne non renseignée quand un filtre est actif (on ne peut pas affirmer qu'elle convient).
     */
    fun lignesASignaler(m: AllergenesMenu, filtre: Set<String>): List<AllergenesLigne> =
        if (filtre.isEmpty()) emptyList()
        else m.lignes.filter { !it.declare || (it.presents + it.traces).any { a -> a in filtre } }

    /** Le filtre ne garde que des codes connus ; il se range en une chaîne locale, triée. */
    fun filtreVersTexte(f: Set<String>): String = f.filter { it in ALLERGENES }.sorted().joinToString(",")

    fun filtreDepuisTexte(t: String?): Set<String> = t.orEmpty().split(",").filter { it in ALLERGENES }.toSet()

    /** Causes que la famille peut annoncer ; les autres (sortie, voyage, stage) viennent des socles sources. */
    val CAUSES_FAMILLE = listOf("absence_annoncee", "panier_fourni", "rendez_vous", "autre")

    fun libelleCause(c: String): String = when (c) {
        "absence_annoncee" -> "Absence annoncée"
        "panier_fourni", "panier_famille" -> "Repas fourni par la famille"
        "rendez_vous" -> "Rendez-vous"
        "sortie_scolaire" -> "Sortie scolaire"
        "voyage" -> "Voyage"
        "stage" -> "Stage"
        "autre" -> "Autre cause"
        else -> c
    }

    fun libelleStatut(s: String): String = when (s) {
        "du" -> "Repas prévu"
        "non_du" -> "Pas de repas"
        "hors_droit" -> "Hors droit"
        "rien" -> "Aucun droit"
        else -> s
    }

    fun intentionReservation(eleveId: String, c: ReserverRepasBody): String =
        "repas-reserve:$eleveId\u001F${c.activiteId}\u001F${c.jours.joinToString(",")}"

    fun intentionAnnulationReservation(eleveId: String, id: String): String = "repas-reservation-annule:$eleveId\u001F$id"

    /** « 2026-09-03T18:00:00 » devient « Possible jusqu'au jeudi 03/09 à 18 h 00 ». */
    fun libelleLimite(limite: String): String =
        "Possible jusqu'au ${libelleJour(LocalDate.parse(limite.take(10)))} à ${limite.substring(11, 13).toInt()} h ${limite.substring(14, 16)}"

    /** Ce qui n'a pas été réservé, avec le motif du serveur ; `null` quand tout est passé. */
    fun refusReservation(r: List<ResultatReservation>): String? =
        r.filter { !it.reservee }.joinToString(" ; ") { "${libelleJour(LocalDate.parse(it.jour))} : ${it.motif.orEmpty()}" }.ifBlank { null }

    fun choixDe(l: List<ChoixDuJour>, activiteId: String, jour: String): ChoixDuJour? =
        l.firstOrNull { it.activiteId == activiteId && it.jour.take(10) == jour.take(10) }

    /** Plat servi : celui choisi, sinon celui par défaut. */
    fun platRetenu(c: ChoixDuJour): String = c.choisi ?: c.defaut

    fun libellePlat(p: PlatAuChoix, c: ChoixDuJour): String = buildString {
        if (p.id == platRetenu(c)) append("✓ ")
        append(p.libelle)
        if (p.vegetarien) append(" (végétarien)")
        if (c.choisi == null && p.id == c.defaut) append(" — par défaut")
    }

    fun intentionChoix(eleveId: String, c: ChoisirPlatBody): String =
        "repas-plat:$eleveId\u001F${c.activiteId}\u001F${c.jour}\u001F${c.platId}"

    /** Lundi de la semaine de `jour`. */
    fun lundi(jour: LocalDate): LocalDate = jour.with(DayOfWeek.MONDAY)

    /** Du lundi au vendredi. */
    fun joursOuvres(lundi: LocalDate): List<LocalDate> = (0L..4L).map { lundi.plusDays(it) }

    private val JOURS = listOf("lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche")

    fun libelleJour(d: LocalDate): String = "${JOURS[d.dayOfWeek.value - 1]} ${"%02d".format(d.dayOfMonth)}/${"%02d".format(d.monthValue)}"

    /** Un menu est montré s'il a au moins un plat ; un jour sans menu publié se lit « Menu non publié ». */
    fun menuDuJour(menus: List<MenuCantine>, jour: LocalDate): MenuCantine? =
        menus.firstOrNull { it.jour.take(10) == jour.toString() && it.publie }

    fun lignes(m: MenuCantine): List<Pair<String, String>> =
        listOf("Entrée" to m.entree, "Plat" to m.plat, "Dessert" to m.dessert).filter { it.second.isNotBlank() }

    /** Cause envoyée : le serveur retient `autre` pour une absence de cause, jamais un texte libre. */
    fun erreurDispense(cause: String): String? = if (cause in CAUSES_FAMILLE) null else "Cause inconnue."

    fun corpsDispense(activiteId: String, jour: String, cause: String) = PoserDispenseBody(activiteId, jour.take(10), cause)

    fun intentionDispense(eleveId: String, c: PoserDispenseBody): String =
        "repas-dispense:$eleveId\u001F${c.activiteId}\u001F${c.jour}\u001F${c.cause}"

    fun intentionAnnulation(eleveId: String, dispenseId: String): String = "repas-annule:$eleveId\u001F$dispenseId"

    /** Dispense à montrer : non annulée, du jour courant ou à venir, la plus proche d'abord. */
    fun dispensesAVenir(l: List<DispenseRepas>, aujourdhui: LocalDate): List<DispenseRepas> =
        l.filter { !it.annulee && it.jour.take(10) >= aujourdhui.toString() }.sortedBy { it.jour }

    /** Dispense déjà posée pour ce jour et ce service (un jour ne se pose qu'une fois). */
    fun dispenseDuJour(l: List<DispenseRepas>, activiteId: String, jour: String): DispenseRepas? =
        l.firstOrNull { !it.annulee && it.activiteId == activiteId && it.jour.take(10) == jour.take(10) }
}

// ---------- Appels ----------

suspend fun ApiClient.allergenesMenus(debut: String, fin: String): List<AllergenesMenu> =
    get("/menus-cantine/allergenes?debut=${ApiClient.q(debut)}&fin=${ApiClient.q(fin)}", ListSerializer(AllergenesMenu.serializer()))

suspend fun ApiClient.activitesRepas(): List<ActiviteRepas> = get("/repas/activites", ListSerializer(ActiviteRepas.serializer()))

suspend fun ApiClient.droitsRepas(eleveId: String, du: String, au: String): List<LigneDroitRepas> =
    get("/eleves/${ApiClient.seg(eleveId)}/repas/droits?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(LigneDroitRepas.serializer()))

suspend fun ApiClient.dispensesRepas(eleveId: String): List<DispenseRepas> =
    get("/eleves/${ApiClient.seg(eleveId)}/repas/dispenses", ListSerializer(DispenseRepas.serializer()))

suspend fun ApiClient.poserDispenseRepas(eleveId: String, corps: PoserDispenseBody, cle: String? = null): DispenseRepas =
    post("/eleves/${ApiClient.seg(eleveId)}/repas/dispenses", json.encodeToString(PoserDispenseBody.serializer(), corps), DispenseRepas.serializer(), cle = cle)

suspend fun ApiClient.annulerDispenseRepas(eleveId: String, dispenseId: String, cle: String? = null): DispenseRepas =
    post("/eleves/${ApiClient.seg(eleveId)}/repas/dispenses/${ApiClient.seg(dispenseId)}/annuler", "{}", DispenseRepas.serializer(), cle = cle)

suspend fun ApiClient.joursRepas(eleveId: String): List<JoursRepasEleve> =
    get("/eleves/${ApiClient.seg(eleveId)}/repas/jours", ListSerializer(JoursRepasEleve.serializer()))

suspend fun ApiClient.demanderJoursRepas(eleveId: String, corps: DemandeJoursBody, cle: String? = null) =
    envoyerSansReponse("POST", "/eleves/${ApiClient.seg(eleveId)}/repas/jours", json.encodeToString(DemandeJoursBody.serializer(), corps), cle = cle)

suspend fun ApiClient.calendrierRepas(eleveId: String, du: String, au: String): List<JourRepas> =
    get("/eleves/${ApiClient.seg(eleveId)}/repas/calendrier?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(JourRepas.serializer()))

suspend fun ApiClient.reserverRepas(eleveId: String, corps: ReserverRepasBody, cle: String? = null): List<ResultatReservation> =
    post("/eleves/${ApiClient.seg(eleveId)}/repas/reservations", json.encodeToString(ReserverRepasBody.serializer(), corps), ListSerializer(ResultatReservation.serializer()), cle = cle)

suspend fun ApiClient.annulerReservationRepas(eleveId: String, reservationId: String, cle: String? = null) =
    envoyerSansReponse("POST", "/eleves/${ApiClient.seg(eleveId)}/repas/reservations/${ApiClient.seg(reservationId)}/annuler", "{}", cle = cle)

suspend fun ApiClient.choixRepas(eleveId: String, du: String, au: String): List<ChoixDuJour> =
    get("/eleves/${ApiClient.seg(eleveId)}/repas/choix?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(ChoixDuJour.serializer()))

suspend fun ApiClient.choisirPlatRepas(eleveId: String, corps: ChoisirPlatBody, cle: String? = null) =
    envoyerSansReponse("POST", "/eleves/${ApiClient.seg(eleveId)}/repas/choix", json.encodeToString(ChoisirPlatBody.serializer(), corps), cle = cle)
