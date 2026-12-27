package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Lot AN10 : mes invitations et note de service. */
class An10Test {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val invitation = """{"id":"i","evenement_id":"ev","titre":"Portes ouvertes","debut":"2027-03-06T09:00:00Z","lieu":null,"message":"Venez","etat":"invite","accompagnants":0,"accompagnants_max":2,"repondre_avant":null,"close":false}"""

    @Test
    fun visibilite_des_modules() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MesInvitations.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), emptyList()).contient(NoteService.MODULE))
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("annonces.publier", "etablissement"))).contient(NoteService.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("annonces.publier", "mes_classes"))).contient(NoteService.MODULE))
    }

    @Test
    fun lire_et_repondre() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /invitations/miennes" to ReponseHttp(200, "[$invitation]"),
                "POST /invitations/i/reponse" to ReponseHttp(200, invitation.replace("\"invite\"", "\"vient\"")),
            ),
        )
        val c = client(s)
        val i = c.mesInvitations().single()
        assertEquals("06/03/2027 à 10:00", MesInvitations.moment(i.debut))
        assertEquals(2, MesInvitations.reponse(i, true, 5).accompagnants)
        assertEquals(0, MesInvitations.reponse(i, false, 2).accompagnants)
        assertEquals("Vous venez", MesInvitations.etat(c.repondreInvitation("i", MesInvitations.reponse(i, true, 1)).etat))
    }

    @Test
    fun note_de_service_brouillon_apercu_publication() = runTest {
        assertEquals(setOf("etablissement"), NoteService.basculer(setOf("direction"), "etablissement"))
        assertEquals(setOf("direction"), NoteService.basculer(setOf("etablissement"), "direction"))
        assertEquals("Choisissez au moins un public.", NoteService.erreur("t", "c", emptySet()))
        assertNull(NoteService.erreur("t", "c", setOf("direction")))
        val s = FauxServeur(
            mapOf(
                "POST /publications" to ReponseHttp(200, """{"id":"p","statut":"brouillon"}"""),
                "POST /publications/p/apercu" to ReponseHttp(200, """{"publication_id":"p","nb_eleves":0,"nb_destinataires":3,"nb_eleves_sans_destinataire":0,"empreinte":"abc"}"""),
                "POST /publications/p/publier" to ReponseHttp(200, """{"id":"p","statut":"publiee"}"""),
            ),
        )
        val c = client(s)
        val id = c.creerNoteService(" Titre ", "Texte", setOf("enseignants")).id
        val a = c.apercuNoteService(id)
        assertEquals("3 destinataires", NoteService.resume(a))
        assertEquals("publiee", c.publierNoteService(id, a).statut)
    }
}
