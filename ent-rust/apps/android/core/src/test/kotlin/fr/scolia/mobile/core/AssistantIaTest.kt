package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Assistant IA mobile (socle 30, CH9b) : décodage du JSON du serveur, requêtes émises, règles d'écran, visibilité par droit. */
class AssistantIaTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val etat = """{"actif":true,"modele_branche":true,"mention":"m","conservation_jours":30,"champ_futur":1,
        "taches":[{"code":"texte.reformuler","avec_modele":true,"ouverte":true},{"code":"message.preparer","avec_modele":true,"ouverte":false}]}"""

    @Test
    fun l_etat_decode_et_dit_quelles_fonctions_sont_ouvertes() = runTest {
        val s = FauxServeur(mapOf("GET /ia/etat" to ReponseHttp(200, etat)))
        val e = client(s).etatIa()
        assertTrue(AssistantIa.tacheOuverte(e, AssistantIa.TACHE_REFORMULER))
        assertFalse(AssistantIa.tacheOuverte(e, AssistantIa.TACHE_MESSAGE))
        assertFalse(AssistantIa.tacheOuverte(e, AssistantIa.TACHE_QUESTION))
        assertEquals("L'assistant est actif. Les échanges ne sont pas conservés au-delà de 30 jours.", AssistantIa.resumeEtat(e))
        assertEquals("L'assistant n'est pas activé dans votre établissement.", AssistantIa.resumeEtat(EtatIa()))
        assertFalse(AssistantIa.tacheOuverte(e.copy(actif = false), AssistantIa.TACHE_REFORMULER))
        assertTrue(AssistantIa.resumeEtat(e.copy(modeleBranche = false)).startsWith("Mode sans modèle"))
    }

    @Test
    fun le_quota_se_lit_en_clair() {
        assertEquals("Il vous reste 47 demandes sur 50 aujourd'hui.", AssistantIa.libelleQuota(ConsommationIa(3, 50, 47)))
        assertEquals("Il vous reste 1 demande sur 50 aujourd'hui.", AssistantIa.libelleQuota(ConsommationIa(49, 50, 1)))
        assertEquals("Quota du jour atteint (50 demandes).", AssistantIa.libelleQuota(ConsommationIa(50, 50, 0)))
        assertEquals("Aucune demande autorisée aujourd'hui.", AssistantIa.libelleQuota(ConsommationIa()))
    }

    @Test
    fun la_mention_ne_manque_jamais_et_le_texte_est_borne() {
        assertEquals(AssistantIa.MENTION_PAR_DEFAUT, AssistantIa.mention(null))
        assertEquals(AssistantIa.MENTION_PAR_DEFAUT, AssistantIa.mention("  "))
        assertEquals("Mention du serveur", AssistantIa.mention("Mention du serveur"))
        assertNull(AssistantIa.texteValide("   "))
        assertEquals("bonjour", AssistantIa.texteValide("  bonjour \n"))
        assertNull(AssistantIa.texteValide("a".repeat(AssistantIa.TEXTE_MAX + 1)))
        assertEquals("a".repeat(AssistantIa.TEXTE_MAX), AssistantIa.texteValide("a".repeat(AssistantIa.TEXTE_MAX)))
        assertEquals("5 / 4000", AssistantIa.compteur("hello"))
    }

    @Test
    fun une_tache_envoie_le_texte_tape_et_rien_d_autre() = runTest {
        val s = FauxServeur(mapOf("POST /ia/taches/texte.reformuler" to ReponseHttp(200,
            """{"tache":"texte.reformuler","mode":"avec_modele","texte":"<b>Bonjour</b>","mention":"IA"}""")))
        val r = client(s).lancerTacheIa("texte.reformuler", "bjr", "k1")
        assertEquals("""{"texte":"bjr"}""", s.recues.single().corps)
        assertEquals("k1", s.recues.single().entetes["Idempotency-Key"])
        // Le texte du modèle reste du texte : l'appli ne le transforme pas (rendu en Text, jamais en HTML).
        assertEquals("<b>Bonjour</b>", r.texte)
        assertEquals("Produit par une IA", AssistantIa.libelleMode(r))
        assertEquals("Réponse automatique, sans modèle", AssistantIa.libelleMode(r.copy(mode = "sans_modele")))
    }

    @Test
    fun la_question_aux_documents_ne_invente_rien_sans_source() = runTest {
        val s = FauxServeur(mapOf(
            "POST /ia/documents/question" to ReponseHttp(200, """{"reponse":null,"sources":[],"mention":"IA"}"""),
        ))
        val r = client(s).questionDocumentIa("cantine ?")
        assertEquals("""{"question":"cantine ?"}""", s.recues.single().corps)
        assertEquals("Je n'ai rien trouvé dans les documents de l'établissement.", AssistantIa.resumeQuestion(r))
        val avec = ReponseDocumentIa("Dix minutes.", listOf(SourceDocumentIa("d1", "Règlement", "…")), "IA")
        assertEquals("Dix minutes.", AssistantIa.resumeQuestion(avec))
        assertEquals("Documents trouvés (aucune réponse rédigée) :", AssistantIa.resumeQuestion(avec.copy(reponse = null)))
    }

    @Test
    fun les_conversations_se_trient_se_lisent_et_s_effacent() = runTest {
        val s = FauxServeur(mapOf(
            "GET /ia/conversations" to ReponseHttp(200, """[{"id":"c1","titre":"Ancienne","cree_le":"2026-12-01T09:00:00Z","maj_le":"2026-12-01T09:00:00Z","effacer_apres":"2027-01-01T09:00:00Z"},
                {"id":"c2","titre":"","eleve_id":"e1","cree_le":"2026-12-18T09:00:00Z","maj_le":"2026-12-18T10:00:00Z","effacer_apres":"2027-01-17T09:00:00Z"}]"""),
            "GET /ia/conversations/c2" to ReponseHttp(200, """{"conversation":{"id":"c2","titre":"","cree_le":"","maj_le":"","effacer_apres":""},
                "messages":[{"rang":2,"auteur":"assistant","contenu":"Voici","cree_le":""},{"rang":1,"auteur":"personne","contenu":"Aide","cree_le":""}],"mention":"IA"}"""),
            "DELETE /ia/conversations/c2" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val l = AssistantIa.conversationsTriees(c.conversationsIa())
        assertEquals(listOf("c2", "c1"), l.map { it.id })
        assertEquals("Conversation sans titre", AssistantIa.titreConversation(l[0]))
        assertEquals("mise à jour le 18/12/2026 · effacée le 17/01/2027 · sur un élève", AssistantIa.detailConversation(l[0]))
        val m = AssistantIa.messagesTries(c.conversationIa("c2").messages)
        assertEquals(listOf("Vous", "Assistant (IA)"), m.map(AssistantIa::libelleAuteur))
        c.effacerConversationIa("c2", "k9")
        assertEquals("k9", s.recues.last().entetes["Idempotency-Key"])
        assertEquals("DELETE", s.recues.last().methode)
    }

    @Test
    fun la_carte_de_brouillon_confirme_sans_corps_et_relit_les_refus() = runTest {
        val s = FauxServeur(mapOf(
            "GET /ia/brouillons/b1" to ReponseHttp(200, """{"id":"b1","commande_code":"message.envoyer","niveau":"N3","etat":"propose","apercu":"Envoi",
                "expire_le":"2026-12-19T18:00:00Z","elements":[{"rang":1,"apercu":"A","retenu":true},{"rang":2,"apercu":"B","retenu":false}],"mention":"IA"}"""),
            "POST /ia/brouillons/b1/confirmer" to ReponseHttp(200, """{"issue":"refuse_reverification","nouvel_apercu":"Autre"}"""),
            "POST /ia/brouillons/b1/abandonner" to ReponseHttp(204, ""),
            "POST /ia/brouillons/b1/elements/2/retenir" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val b = c.brouillonIa("b1")
        assertTrue(AssistantIa.confirmable(b))
        assertFalse(AssistantIa.confirmable(b.copy(etat = "execute")))
        assertFalse(AssistantIa.confirmable(b.copy(elements = b.elements.map { it.copy(retenu = false) })))
        assertEquals("À confirmer", AssistantIa.libelleEtatBrouillon(b))
        assertEquals("Niveau 3 : confirmation renforcée", AssistantIa.libelleNiveau(b.niveau))
        val issue = c.confirmerBrouillonIa("b1", "k1")
        // Le serveur refuse tout paramètre sur la confirmation : aucun corps.
        assertNull(s.recues.last().corps)
        assertTrue(AssistantIa.messageIssue(issue).contains("rien n'a été exécuté"))
        assertEquals("Fait. L'action a été exécutée sous votre nom.", AssistantIa.messageIssue(IssueConfirmationIa("execute")))
        c.retenirElementIa("b1", 2, true, "k2")
        assertEquals("""{"retenu":true}""", s.recues.last().corps)
        c.abandonnerBrouillonIa("b1", "k3")
        assertEquals(listOf("k1", "k2", "k3"), s.recues.drop(1).map { it.entetes["Idempotency-Key"] })
    }

    @Test
    fun preparer_un_message_vise_un_fil_et_n_envoie_rien() = runTest {
        val s = FauxServeur(mapOf("POST /ia/messages/preparer" to ReponseHttp(200, """{"brouillon_id":"b7","apercu":"Réponse","mention":"IA"}""")))
        val r = client(s).preparerMessageIa("f1", "Dites oui", "k1")
        assertEquals("b7", r.brouillonId)
        assertEquals("""{"consigne":"Dites oui","fil_id":"f1"}""", s.recues.single().corps)
    }

    @Test
    fun la_demande_de_carte_est_complete_ou_dit_ce_qui_manque() {
        val ok = AbsenceAnnoncee.demande("e1", "u1", "2026-12-29", "2026-12-29", "matin", "autre")
        assertEquals(6, ok.corps!!.parametres.size)
        assertNull(AbsenceAnnoncee.demande("e1", "u1", "2026-12-29", "2026-12-29", "matin", null).corps)
        assertNull(AbsenceAnnoncee.demande("e1", "u1", "", "2026-12-29", "journee", "autre").corps)
        assertNull(AbsenceAnnoncee.demande("e1", "u1", "2026-12-29", "2026-12-30", "matin", "autre").corps)
        assertTrue(AbsenceAnnoncee.ouverte(listOf(Droit("absences.declarer", "etablissement"))))
        assertFalse(AbsenceAnnoncee.ouverte(emptyList()))
    }

    @Test
    fun l_appel_dicte_ne_pointe_que_ce_qui_est_complet() {
        val p = PropositionAppelIa(marques = listOf(MarqueDicteeIa("1", "A", "absent"), MarqueDicteeIa("2", "B", "retard")), ambigus = listOf("C ou D"))
        assertEquals(listOf("1"), AppelDicte.applicables(p).map { it.eleveId })
        assertEquals("B : retard, durée à préciser à la main", AppelDicte.libelle(p.marques[1]))
        assertEquals(1, AppelDicte.reste(p).size)
    }

    @Test
    fun l_assistant_se_montre_au_personnel_avec_le_droit_seulement() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        val droit = listOf(Droit("ia.utiliser", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), droit).contient(AssistantIa.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(AssistantIa.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), droit).contient(AssistantIa.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), droit).contient(AssistantIa.MODULE))
        assertEquals("/ia/", AssistantIa.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "assistant_ia",
            mapOf(
                "etat" to { c -> c.etatIa() },
                "consommation" to { c -> c.consommationIa() },
                "tache" to { c -> c.lancerTacheIa("texte.reformuler", "bjr") },
                "metiers" to { c -> c.metiersIa() },
                "metier_choix" to { c -> c.choixMetierIa("documents.pieces_manquantes", "pot") },
                "metier" to { c -> c.lancerMetierIa("documents.pieces_manquantes", DemandeMetierIaBody("00000000-0000-4000-8000-000000000001")) },
                "question" to { c -> c.questionDocumentIa("règlement ?") },
                "message_preparer" to { c -> c.preparerMessageIa("00000000-0000-4000-8000-000000000001", "oui") },
                "conversations" to { c -> c.conversationsIa() },
                "conversation" to { c -> c.conversationIa("00000000-0000-4000-8000-000000000001") },
                "brouillon" to { c -> c.brouillonIa("00000000-0000-4000-8000-000000000001") },
                "confirmation" to { c -> c.confirmerBrouillonIa("00000000-0000-4000-8000-000000000001") },
                "appel_dicte" to { c -> c.dicterAppelIa("00000000-0000-4000-8000-000000000001", "Léo absent") },
                "declaration" to { c -> c.lireAbsenceIa("Léo sera absent demain matin") },
                "preparation" to { c -> c.preparerBrouillonIa(PreparerBrouillonIaBody(AbsenceAnnoncee.COMMANDE, emptyList())) },
            ),
        )
    }
}
