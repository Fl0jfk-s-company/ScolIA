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
    fun attentes_d_une_campagne() = runTest {
        val s = FauxServeur(mapOf("GET /publications/mes-attentes" to ReponseHttp(200,
            """[{"publication_id":"p1","attente_id":"a1","titre":"Sortie","type_attente":"formulaire","libelle":"Autorisation","echeance":"2026-03-05","eleve_id":"e1","eleve_prenom":"Léa","etat":"a_faire","lien":"/web/formulaires"}]""")))
        val l = client(s).mesAttentes()
        assertEquals("Autorisation · Léa · attendu avant le 05/03/2026", Annonces.libelleAttente(l[0]))
        assertEquals(1, Annonces.attentesDe(l, "p1").size)
        assertEquals(0, Annonces.attentesDe(l, "p2").size)
        assertEquals("Répondre dans « Formulaires ».", Annonces.ouRepondre(l[0].type))
    }

    @Test
    fun accuse_de_lecture() = runTest {
        assertEquals("/publications/b/lue", Annonces.lue("b"))
        val s = FauxServeur(mapOf("POST /publications/b/lue" to ReponseHttp(200, """{"lue":true}""")))
        client(s).accuserLecture("b")
    }

    @Test
    fun prise_de_connaissance_demandee_faite_ou_a_refaire() = runTest {
        val l = """[
          {"id":"p","nature":"note_service","importance":"normale","titre":"Règlement","corps":"Texte","publiee_le":"2026-03-05T08:00:00Z","lue":true,"prise_requise":true,"prise_faite":false,"prise_echeance":"2026-03-20"},
          {"id":"q","nature":"annonce","importance":"normale","titre":"Sortie","corps":"Texte","publiee_le":"2026-03-04T08:00:00Z","lue":true,"prise_requise":true,"prise_faite":true,"prise_echeance":null},
          {"id":"r","nature":"annonce","importance":"normale","titre":"Menu","corps":"Texte","publiee_le":"2026-03-03T08:00:00Z","lue":true}]"""
        val s = FauxServeur(
            mapOf(
                "GET /publications/fil" to ReponseHttp(200, l),
                "POST /publications/p/prise-de-connaissance" to ReponseHttp(200, """{"publication_id":"p","version":1,"pris_le":"2026-03-06T09:00:00Z"}"""),
            ),
        )
        val c = client(s)
        val fil = Annonces.ordonner(c.filAnnonces())
        assertEquals(listOf(true, false, false), fil.map { Annonces.priseAFaire(it) })
        assertEquals(1, Annonces.nonPrises(fil))
        assertEquals("Prise de connaissance à faire avant le 20/03/2026", Annonces.libellePrise(fil[0]))
        assertEquals("Prise de connaissance faite", Annonces.libellePrise(fil[1]))
        assertEquals(null, Annonces.libellePrise(fil[2]))
        assertTrue(Annonces.detail(fil[0]).endsWith("à accuser"))
        assertEquals("/publications/p/prise-de-connaissance", Annonces.priseDeConnaissance("p"))
        assertEquals(1, c.prendreConnaissance("p").version)
    }
}
