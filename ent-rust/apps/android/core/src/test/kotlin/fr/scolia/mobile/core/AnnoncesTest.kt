package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** Informations de l'établissement (socle 17) : fil, tri, accusé de lecture. */
class AnnoncesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val fil = """[
      {"id":"b","nature":"annonce","statut":"publiee","version":1,"epinglee":false,"importance":"normale","titre":"Réunion","chapeau":"Résumé","corps":"Détails","publiee_le":"2026-03-05T08:00:00Z","eleve_id":null,"lue":false},
      {"id":"a","nature":"note_service","statut":"publiee","version":2,"epinglee":true,"importance":"importante","titre":"Fermeture","chapeau":null,"corps":"Le site ferme.","publiee_le":"2026-03-01T08:00:00Z","eleve_id":"e1","lue":true},
      {"id":"c","nature":"actualite","statut":"publiee","version":1,"epinglee":false,"importance":"normale","titre":"Sortie","chapeau":null,"corps":"","publiee_le":"2026-03-07T08:00:00Z","eleve_id":null,"lue":true}]"""

    @Test
    fun module_pour_tous_les_profils() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_ANNONCES))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_ANNONCES))
        assertTrue(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_ANNONCES))
    }

    @Test
    fun fil_tri_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /publications/fil" to ReponseHttp(200, fil)))
        val l = Annonces.ordonner(client(s).filAnnonces())
        // L'épinglée d'abord, puis la plus récente.
        assertEquals(listOf("a", "c", "b"), l.map { it.id })
        assertEquals("1 information non lue", Annonces.resume(l))
        assertEquals("épinglée · importante · Note de service · 01/03/2026", Annonces.detail(l[0]))
        assertEquals("Annonce · 05/03/2026 · non lue", Annonces.detail(l[2]))
        assertEquals("Résumé\n\nDétails", Annonces.texte(l[2]))
        assertEquals("Tout est lu.", Annonces.resume(l.filter { it.lue }))
        assertEquals("Aucune information pour le moment.", Annonces.resume(emptyList()))
    }

    @Test
    fun accuse_de_lecture() = runTest {
        assertEquals("/publications/b/lue", Annonces.lue("b"))
        val s = FauxServeur(mapOf("POST /publications/b/lue" to ReponseHttp(200, """{"lue":true}""")))
        client(s).accuserLecture("b")
    }
}
