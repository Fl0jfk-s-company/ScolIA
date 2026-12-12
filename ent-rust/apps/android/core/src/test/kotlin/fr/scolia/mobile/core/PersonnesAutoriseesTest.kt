package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Personnes autorisées de l'enfant, côté famille (socle 4, lecture seule). */
class PersonnesAutoriseesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val json = """[
      {"id":"c2","personne":{"id":"p2","nom":"Martin","prenom":"Paul","civilite":"M.","email":null,"telephone":"06 11 22 33 44","telephone_2":"06 11 22 33 44","adresse":null,"a_compte":false,"represente_eleve":false,"fusionnee_dans":null},"relation":"voisin","ordre":2,"peut_recuperer":true,"statut":"propose","commentaire":null},
      {"id":"c1","personne":{"id":"p1","nom":"Durand","prenom":"Anne","civilite":"Mme","telephone":null,"a_compte":true,"represente_eleve":false,"fusionnee_dans":null},"relation":"grand-mère","ordre":1,"peut_recuperer":true,"statut":"valide","commentaire":"Le mercredi"},
      {"id":"c3","personne":{"id":"p3","nom":"Petit","prenom":null,"telephone":"07 00 00 00 00"},"relation":"","ordre":3,"peut_recuperer":false,"statut":"valide"}]"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Module.PERSONNES_AUTORISEES))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(Module.PERSONNES_AUTORISEES))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(Module.PERSONNES_AUTORISEES))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun decode_ordonne_et_libelle() = runTest {
        val s = FauxServeur(mapOf("GET /dossier/eleves/e1/contacts" to ReponseHttp(200, json)))
        val l = client(s).contactsEleve("e1")
        assertEquals(3, l.size)
        val o = PersonnesAutorisees.ordonner(l)
        // Autorisée validée d'abord ; la proposition non validée n'est pas « autorisée ».
        assertEquals(listOf("c1", "c2", "c3"), o.map { it.id })
        assertEquals(1, PersonnesAutorisees.nbAutorisees(l))
        assertEquals("Mme Anne Durand", PersonnesAutorisees.nom(o[0]))
        assertEquals("Petit", PersonnesAutorisees.nom(o[2]))
        assertEquals("Grand-mère · Autorisée à récupérer l'enfant", PersonnesAutorisees.detail(o[0]))
        assertEquals("Contact d'urgence seulement", PersonnesAutorisees.detail(o[2]))
        assertEquals("Voisin · En attente de confirmation par l'établissement", PersonnesAutorisees.detail(o[1]))
    }

    @Test
    fun telephones_sans_doublon() = runTest {
        val s = FauxServeur(mapOf("GET /dossier/eleves/e1/contacts" to ReponseHttp(200, json)))
        val l = client(s).contactsEleve("e1")
        assertEquals(listOf("06 11 22 33 44"), PersonnesAutorisees.telephones(l.first { it.id == "c2" }))
        assertEquals(emptyList(), PersonnesAutorisees.telephones(l.first { it.id == "c1" }))
    }

    @Test
    fun refus_du_serveur_remonte() = runTest {
        val s = FauxServeur(mapOf("GET /dossier/eleves/e1/contacts" to ReponseHttp(403, "interdit")))
        runCatching { client(s).contactsEleve("e1") }.let { assertTrue(it.exceptionOrNull() is ErreurApi.Interdit) }
    }
}
