package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Écrire à la famille d'un élève (socle 16) : aperçu des destinataires calculés par le serveur, envoi, clés. */
class EcrireFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val deuxFoyers = """{"eleve_id":"e1","decision":{"Permis":"Enseignant"},"destinataire_est_l_eleve":false,"conversations":[
      {"numero":1,"destinataires":[{"nom_affiche":"Mme Durand","lien":"mère","raison":"responsable"},{"nom_affiche":"M. Durand","lien":"père","raison":"responsable"}]},
      {"numero":2,"destinataires":[{"nom_affiche":"Mme Martin","lien":"belle-mère","raison":"responsable"}]}],"exclus":1}"""
    private val refuse = """{"eleve_id":"e2","decision":{"Refuse":{"Reglage":"FamillesVersProfesseurs"}},"destinataire_est_l_eleve":false,"conversations":[],"exclus":0}"""

    @Test
    fun module_pour_le_personnel_qui_peut_ecrire_et_chercher() {
        val d = listOf(Droit("messagerie.eleve", "mes_classes"), Droit("eleves.annuaire", "mes_classes"))
        assertTrue(Capacites.espacePour(me("prof"), d).contient(Module.ECRIRE_FAMILLE))
        assertFalse(Capacites.espacePour(me("prof"), d.take(1)).contient(Module.ECRIRE_FAMILLE))
        assertFalse(Capacites.espacePour(me("prof"), d.drop(1)).contient(Module.ECRIRE_FAMILLE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Module.ECRIRE_FAMILLE))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("prof"), d).modules.last())
    }

    @Test
    fun apercu_permis_deux_foyers() = runTest {
        val s = FauxServeur(mapOf("GET /messagerie/eleves/e1/destinataires" to ReponseHttp(200, deuxFoyers)))
        val a = client(s).apercuDestinataires("e1")
        assertTrue(EcrireFamille.permis(a))
        assertEquals(3, EcrireFamille.nbDestinataires(a))
        assertEquals(listOf("Foyer 1 : Mme Durand (mère), M. Durand (père)", "Foyer 2 : Mme Martin (belle-mère)"), EcrireFamille.lignesDestinataires(a))
        assertEquals("2 conversations seront ouvertes, une par foyer.", EcrireFamille.resume(a, "Léa"))
        assertEquals("1 responsable ne recevra pas ce message.", EcrireFamille.mentionExclus(a))
    }

    @Test
    fun apercu_refuse_ne_donne_pas_la_cause() = runTest {
        val s = FauxServeur(mapOf("GET /messagerie/eleves/e2/destinataires" to ReponseHttp(200, refuse)))
        val a = client(s).apercuDestinataires("e2")
        assertFalse(EcrireFamille.permis(a))
        assertEquals(EcrireFamille.REFUS, EcrireFamille.resume(a, "Paul"))
        assertNull(EcrireFamille.mentionExclus(a))
    }

    @Test
    fun eleve_majeur_ecrit_a_l_eleve() {
        val a = ApercuDestinataires("e3", Json.parseToJsonElement("""{"Permis":"Secretariat"}"""), true, listOf(ConversationApercu(1, listOf(DestinataireApercu("Paul Petit", "", "eleve_majeur")))))
        assertEquals("Élève majeur : votre message sera adressé à Paul lui-même.", EcrireFamille.resume(a, "Paul"))
        assertEquals(listOf("Paul Petit"), EcrireFamille.lignesDestinataires(a))
    }

    @Test
    fun saisie_controlee() {
        assertEquals("Donnez un objet à votre message.", EcrireFamille.erreur(" ", "x"))
        assertEquals("Écrivez votre message.", EcrireFamille.erreur("Devoir", "  \n"))
        assertTrue(EcrireFamille.erreur("x".repeat(201), "m")!!.contains("200"))
        assertTrue(EcrireFamille.erreur("o", "m".repeat(20_001))!!.contains("20000"))
        assertNull(EcrireFamille.erreur("Devoir non rendu", "Bonjour, ..."))
    }

    @Test
    fun envoi_porte_la_cle_et_le_texte_net_sans_motif_d_urgence() = runTest {
        val rep = """{"fil":{"id":"f1","eleve_id":"e1","sujet":"Devoir","created_by_user_id":"u","created_at":"2026-12-12T10:00:00Z","last_message_at":"2026-12-12T10:00:00Z","archive":false,"priorite":"normale","nb_non_lus":0},"messages":[],"autres_fils":["f2"]}"""
        val s = FauxServeur(mapOf("POST /messages/fils" to ReponseHttp(201, rep)))
        val corps = EcrireFamille.corps("e1", " Devoir ", " Bonjour \r\n")
        val r = client(s).ecrireALaFamille(corps, cle = "k5")
        assertEquals("Votre message est envoyé dans 2 conversations (une par foyer).", EcrireFamille.libelleEnvoye(r))
        val req = s.recues.single()
        assertEquals("k5", req.entetes["Idempotency-Key"])
        val j = Json.parseToJsonElement(req.corps!!).jsonObject
        assertEquals(setOf("eleve_id", "sujet", "message"), j.keys)
        assertEquals("Devoir", j["sujet"]!!.jsonPrimitive.content)
        assertEquals("Bonjour", j["message"]!!.jsonPrimitive.content)
        assertEquals(EcrireFamille.intention(corps), EcrireFamille.intention(EcrireFamille.corps("e1", "Devoir", "Bonjour")))
        assertTrue(EcrireFamille.intention(corps) != EcrireFamille.intention(EcrireFamille.corps("e2", "Devoir", "Bonjour")))
    }

    @Test
    fun un_seul_foyer_et_plage_calme() {
        val f = FilOuvert(MsgFil("f1", "e1", null, "S", "u", "", ""), emptyList(), "2026-12-13T07:00:00Z")
        assertEquals("Votre message est envoyé. Il sera remis aux familles à la fin de la plage calme.", EcrireFamille.libelleEnvoye(f))
    }
}
