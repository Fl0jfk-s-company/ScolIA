package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Restauration mobile (socle 40) : décodage du JSON du serveur, requêtes émises, règles d'écran. */
class RestaurationTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun les_menus_publies_se_decodent_et_se_cherchent_par_jour() = runTest {
        val s = FauxServeur(mapOf("GET /menus-cantine?debut=2026-12-07&fin=2026-12-11" to ReponseHttp(200,
            """[{"id":"m1","jour":"2026-12-07","entree":"Salade","plat":"Poulet","dessert":"","notes":"Sans porc","publie":true,"champ_futur":1},
               {"id":"m2","jour":"2026-12-08","entree":"","plat":"Pâtes","dessert":"Fruit","notes":"","publie":false}]""")))
        val l = client(s).menusCantine("2026-12-07", "2026-12-11")
        val lundi = Restauration.menuDuJour(l, LocalDate.of(2026, 12, 7))!!
        assertEquals(listOf("Entrée" to "Salade", "Plat" to "Poulet"), Restauration.lignes(lundi))
        assertEquals("Sans porc", lundi.notes)
        assertNull(Restauration.menuDuJour(l, LocalDate.of(2026, 12, 8)), "un brouillon n'est pas montré")
    }

    @Test
    fun la_semaine_va_du_lundi_au_vendredi() {
        val l = Restauration.lundi(LocalDate.of(2026, 12, 10))
        assertEquals(LocalDate.of(2026, 12, 7), l)
        assertEquals(5, Restauration.joursOuvres(l).size)
        assertEquals("lundi 07/12", Restauration.libelleJour(l))
    }

    @Test
    fun le_calendrier_des_droits_decode_la_phrase_du_serveur() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1/repas/droits?du=2026-12-07&au=2026-12-11" to ReponseHttp(200,
            """[{"jour":"2026-12-07","activite_id":"a1","statut":"du","cause":null,"causes":[],"explication":"Repas prévu au forfait"},
               {"jour":"2026-12-08","activite_id":"a1","statut":"non_du","cause":"voyage","causes":["voyage"],"explication":"Pas de repas : voyage"}]""")))
        val l = client(s).droitsRepas("e1", "2026-12-07", "2026-12-11")
        assertEquals("Repas prévu", Restauration.libelleStatut(l[0].statut))
        assertEquals("Voyage", Restauration.libelleCause(l[1].cause!!))
        assertEquals("Pas de repas : voyage", l[1].explication)
    }

    @Test
    fun la_dispense_envoie_une_cause_codee_et_jamais_de_texte_libre() = runTest {
        assertNull(Restauration.erreurDispense("panier_fourni"))
        assertNotNull(Restauration.erreurDispense("voyage"), "les causes des socles sources ne se posent pas à la main")
        val corps = Restauration.corpsDispense("a1", "2026-12-08T00:00:00Z", "rendez_vous")
        assertEquals("2026-12-08", corps.jour)
        val s = FauxServeur(mapOf("POST /eleves/e1/repas/dispenses" to ReponseHttp(201,
            """{"id":"d1","eleve_id":"e1","activite_id":"a1","jour":"2026-12-08","motif":"rendez_vous","cause":"rendez_vous","cause_libelle":"rendez-vous","source":"parent","annulee":false}""")))
        val d = client(s).poserDispenseRepas("e1", corps, cle = "k1")
        assertEquals("d1", d.id)
        val q = s.recues.single()
        assertEquals("k1", q.entetes["Idempotency-Key"])
        val c = Json.parseToJsonElement(q.corps!!).jsonObject
        assertEquals("rendez_vous", c["cause"]!!.jsonPrimitive.content)
        assertFalse(c.containsKey("motif"))
        assertTrue(Restauration.intentionDispense("e1", corps) != Restauration.intentionDispense("e1", corps.copy(cause = "autre")))
    }

    @Test
    fun les_dispenses_a_venir_et_l_annulation() = runTest {
        val s = FauxServeur(mapOf(
            "GET /eleves/e1/repas/dispenses" to ReponseHttp(200,
                """[{"id":"d1","eleve_id":"e1","activite_id":"a1","jour":"2026-12-09","cause":"autre","cause_libelle":"autre","source":"parent","annulee":false},
                   {"id":"d2","eleve_id":"e1","activite_id":"a1","jour":"2026-12-02","cause":"autre","source":"parent","annulee":false},
                   {"id":"d3","eleve_id":"e1","activite_id":"a1","jour":"2026-12-10","cause":"autre","source":"parent","annulee":true}]"""),
            "POST /eleves/e1/repas/dispenses/d1/annuler" to ReponseHttp(200,
                """{"id":"d1","eleve_id":"e1","activite_id":"a1","jour":"2026-12-09","cause":"autre","source":"parent","annulee":true}"""),
        ))
        val c = client(s)
        val l = c.dispensesRepas("e1")
        val avenir = Restauration.dispensesAVenir(l, LocalDate.of(2026, 12, 7))
        assertEquals(listOf("d1"), avenir.map { it.id })
        assertNotNull(Restauration.dispenseDuJour(l, "a1", "2026-12-09"))
        assertNull(Restauration.dispenseDuJour(l, "a1", "2026-12-10"), "une dispense annulée ne compte plus")
        assertTrue(c.annulerDispenseRepas("e1", "d1", cle = "k2").annulee)
    }

    @Test
    fun le_calendrier_des_repas_et_la_reservation() = runTest {
        val s = FauxServeur(mapOf(
            "GET /eleves/e1/repas/calendrier?du=2026-12-07&au=2026-12-11" to ReponseHttp(200,
                """[{"jour":"2026-12-07","activite_id":"a1","service":"Déjeuner","statut":"rien","explication":"Pas de repas réservé","peut_reserver":true,"limite":"2026-12-06T18:00:00"}]"""),
            "POST /eleves/e1/repas/reservations" to ReponseHttp(200, """[{"jour":"2026-12-07","reservee":false,"motif":"le service est fermé ce jour"}]"""),
            "POST /eleves/e1/repas/reservations/r1/annuler" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val l = c.calendrierRepas("e1", "2026-12-07", "2026-12-11").single()
        assertTrue(l.peutReserver)
        assertEquals("Possible jusqu'au dimanche 06/12 à 18 h 00", Restauration.libelleLimite(l.limite!!))
        val r = c.reserverRepas("e1", ReserverRepasBody("a1", listOf("2026-12-07")), cle = "k3")
        assertEquals("lundi 07/12 : le service est fermé ce jour", Restauration.refusReservation(r))
        c.annulerReservationRepas("e1", "r1", cle = "k4")
    }

    @Test
    fun le_plat_se_choisit_avant_l_heure_limite() = runTest {
        val s = FauxServeur(mapOf(
            "GET /eleves/e1/repas/choix?du=2026-12-07&au=2026-12-11" to ReponseHttp(200,
                """[{"jour":"2026-12-07","activite_id":"a1","service":"Déjeuner","plats":[{"id":"p1","libelle":"Poulet","vegetarien":false},{"id":"p2","libelle":"Gratin","vegetarien":true}],"choisi":null,"defaut":"p1","limite":"2026-12-06T18:00:00","modifiable":true}]"""),
            "POST /eleves/e1/repas/choix" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val jour = c.choixRepas("e1", "2026-12-07", "2026-12-11").single()
        assertEquals("✓ Poulet — par défaut", Restauration.libellePlat(jour.plats[0], jour))
        assertEquals("Gratin (végétarien)", Restauration.libellePlat(jour.plats[1], jour))
        assertNotNull(Restauration.choixDe(listOf(jour), "a1", "2026-12-07"))
        assertNull(Restauration.choixDe(listOf(jour), "a1", "2026-12-08"))
        c.choisirPlatRepas("e1", ChoisirPlatBody("a1", "2026-12-07", "p2"), cle = "k5")
    }

    @Test
    fun les_activites_decodent() = runTest {
        val s = FauxServeur(mapOf("GET /repas/activites" to ReponseHttp(200, """[{"id":"a1","code":"midi","libelle":"Déjeuner","kind":"demi_pension","actif":true}]""")))
        assertEquals("Déjeuner", client(s).activitesRepas().single().libelle)
    }

    private fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)

    @Test
    fun les_repas_se_montrent_aux_eleves_et_aux_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Restauration.MODULE))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(Restauration.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes"))).contient(Restauration.MODULE))
    }

    private val allergenes = """[{"menu_id":"m1","jour":"2026-12-07","publie":true,"lignes":[
        {"ligne":"entree","declare":true,"presents":["celeri","moutarde"],"traces":["gluten"]},
        {"ligne":"plat","declare":true,"presents":[],"traces":[]},
        {"ligne":"dessert","declare":false,"presents":[],"traces":[]}]},
        {"menu_id":"m2","jour":"2026-12-08","publie":false,"lignes":[]}]"""

    @Test
    fun les_allergenes_se_lisent_sans_confondre_non_renseigne_et_aucun() = runTest {
        val s = FauxServeur(mapOf("GET /menus-cantine/allergenes?debut=2026-12-07&fin=2026-12-11" to ReponseHttp(200, allergenes)))
        val l = client(s).allergenesMenus("2026-12-07", "2026-12-11")
        val lundi = Restauration.allergenesDuJour(l, LocalDate.of(2026, 12, 7))!!
        assertEquals("Contient : Céleri, Moutarde · Traces possibles : Gluten", Restauration.texteAllergenes(lundi.lignes[0]))
        assertEquals("Aucun allergène déclaré", Restauration.texteAllergenes(lundi.lignes[1]))
        assertEquals("Allergènes non renseignés", Restauration.texteAllergenes(lundi.lignes[2]))
        assertNull(Restauration.allergenesDuJour(l, LocalDate.of(2026, 12, 8)), "un brouillon n'est pas montré")
        assertEquals(14, Restauration.ALLERGENES.size)
        assertTrue(Restauration.ALLERGENES.all { Restauration.libelleAllergene(it) != it })
    }

    @Test
    fun le_filtre_personnel_signale_et_reste_local() = runTest {
        val l = Json { ignoreUnknownKeys = true }.decodeFromString(kotlinx.serialization.builtins.ListSerializer(AllergenesMenu.serializer()), allergenes)
        val m = l[0]
        assertTrue(Restauration.lignesASignaler(m, emptySet()).isEmpty(), "sans filtre, rien n'est signalé")
        assertEquals(listOf("entree", "dessert"), Restauration.lignesASignaler(m, setOf("gluten")).map { it.ligne }, "traces comprises, non renseigné compris")
        assertEquals(listOf("dessert"), Restauration.lignesASignaler(m, setOf("lait")).map { it.ligne }, "non renseigné : on ne peut pas affirmer")
        val t = Restauration.filtreVersTexte(setOf("lait", "gluten", "inconnu"))
        assertEquals("gluten,lait", t)
        assertEquals(setOf("gluten", "lait"), Restauration.filtreDepuisTexte(t))
        assertEquals(emptySet(), Restauration.filtreDepuisTexte(null))
    }
}
