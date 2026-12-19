package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.Clock
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Menus de la cantine (socle 40, lecture seule). */
class CantineTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val menus = """[
      {"id":"m2","jour":"2026-12-15","entree":"Salade verte","plat":"Poulet rôti","dessert":"Compote","notes":"Menu végétarien disponible","publie":true},
      {"id":"m1","jour":"2026-12-14","entree":"","plat":"Gratin de pâtes","dessert":"Yaourt","notes":"","publie":true},
      {"id":"m3","jour":"2026-12-16","entree":"Soupe","plat":"Poisson","dessert":"Fruit","notes":"","publie":false}]"""

    @Test
    fun module_pour_la_famille_et_l_eleve() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_CANTINE))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_CANTINE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(MODULE_CANTINE))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun semaine_du_lundi_au_dimanche() {
        assertEquals("2026-12-14" to "2026-12-20", Cantine.semaine(LocalDate.of(2026, 12, 16)))
        assertEquals("2026-12-14" to "2026-12-20", Cantine.semaine(LocalDate.of(2026, 12, 14)))
        assertEquals("2026-12-14" to "2026-12-20", Cantine.semaine(LocalDate.of(2026, 12, 20)))
        assertEquals("2026-12-21" to "2026-12-27", Cantine.semaine(LocalDate.of(2026, 12, 16), 1))
        assertEquals("2026-12-07" to "2026-12-13", Cantine.semaine(LocalDate.of(2026, 12, 16), -1))
        assertEquals("2026-12-28" to "2027-01-03", Cantine.semaine(LocalDate.of(2026, 12, 30)))
    }

    @Test
    fun aujourdhui_est_le_jour_de_paris() {
        // 23 h 30 UTC le 14 décembre = 00 h 30 le 15 à Paris.
        val h = Clock.fixed(Instant.parse("2026-12-14T23:30:00Z"), ZoneOffset.UTC)
        assertEquals(LocalDate.of(2026, 12, 15), Cantine.aujourdhui(h))
    }

    @Test
    fun libelles_en_francais() {
        assertEquals("Lundi 14 décembre", Cantine.libelleJour("2026-12-14"))
        assertEquals("Samedi 1 août", Cantine.libelleJour("2026-08-01"))
        assertEquals("illisible", Cantine.libelleJour("illisible"))
        assertEquals("Semaine du 14 au 20 décembre", Cantine.libelleSemaine("2026-12-14"))
        assertEquals("Semaine du 28 décembre au 3 janvier", Cantine.libelleSemaine("2026-12-28"))
    }

    @Test
    fun menus_publies_tries_et_lignes() = runTest {
        val s = FauxServeur(mapOf("GET /menus-cantine?debut=2026-12-14&fin=2026-12-20" to ReponseHttp(200, menus)))
        val l = Cantine.publies(client(s).menusCantine("2026-12-14", "2026-12-20"))
        assertEquals(listOf("m1", "m2"), l.map { it.id })
        assertEquals(listOf("Plat : Gratin de pâtes", "Dessert : Yaourt"), Cantine.lignes(l[0]))
        assertEquals(
            listOf("Entrée : Salade verte", "Plat : Poulet rôti", "Dessert : Compote", "Menu végétarien disponible"),
            Cantine.lignes(l[1]),
        )
        assertEquals("/menus-cantine?debut=2026-12-14&fin=2026-12-20", s.recues.single().url.removePrefix(FauxServeur.BASE))
    }

    @Test
    fun un_menu_par_jour() {
        val a = MenuCantine("a", "2026-12-14", plat = "Ancien")
        val b = MenuCantine("b", "2026-12-14", plat = "Nouveau")
        assertEquals(listOf("b"), Cantine.publies(listOf(a, b)).map { it.id })
    }
}
