package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Santé mobile (socle 34, S11) : décodage du JSON du serveur, requêtes émises, règles d'écran. */
class SanteTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val file = """{"infirmerie":{"ouverte":true,"cause":null,"fermeture":null,"fermetures_a_venir":[],"consigne":null},
        "en_route":[{"id":"m1","eleve_id":"e1","eleve_nom":"Durand Léa","classe":"6A","origine":"classe","urgent":true,"envoye_le":"2026-12-05T09:00:00Z",
          "arrivee_le":null,"a_posteriori":false,"contexte":"journee","confidentiel":false,"issue":null,"mesures":[],"a_valider":false,"annule":false,"corrections":0}],
        "presents":[{"id":"m2","eleve_id":"e2","eleve_nom":"Martin Tom","classe":null,"origine":"accueil","urgent":false,"arrivee_le":"2026-12-05T09:10:00Z",
          "repos_jusqua":"2026-12-05T09:40:00Z","confidentiel":false,"mesures":[],"champ_futur":3}],
        "a_valider":[]}"""

    @Test
    fun la_file_decode_la_reponse_du_serveur() = runTest {
        val s = FauxServeur(mapOf("GET /sante/mouvements/file" to ReponseHttp(200, file)))
        val f = client(s).fileInfirmerie()
        assertTrue(f.infirmerie.ouverte)
        assertEquals("Durand Léa", f.enRoute.single().eleveNom)
        assertTrue(f.enRoute.single().urgent)
        assertEquals("2026-12-05T09:40:00Z", f.presents.single().reposJusqua)
        assertNull(f.presents.single().issue)
    }

    @Test
    fun l_infirmerie_fermee_se_lit_avec_sa_cause() = runTest {
        val s = FauxServeur(mapOf("GET /sante/infirmerie/etat" to ReponseHttp(200,
            """{"ouverte":false,"cause":"fermeture","fermeture":{"id":"f1","debut":"2026-12-05T08:00:00Z","fin_prevue":null,"motif":"formation","declaree_le":"2026-12-04T10:00:00Z","rouverte_le":null},"fermetures_a_venir":[],"consigne":"Appelez le 15 en cas d'urgence"}""")))
        val e = client(s).etatInfirmerie()
        assertFalse(e.ouverte)
        assertEquals("Infirmerie fermée", Sante.libelleCause(e.cause))
        assertEquals("formation", e.fermeture?.motif)
    }

    @Test
    fun l_arrivee_envoie_l_eleve_et_la_cle() = runTest {
        val s = FauxServeur(mapOf("POST /sante/mouvements/arrivees" to ReponseHttp(200, """{"id":"m3","eleve_id":"e1","issue":null,"eleve_nom":"x"}""")))
        val r = client(s).enregistrerArrivee(ArriveeBody("e1"), cle = "k1")
        assertEquals("m3", r.id)
        val q = s.recues.single()
        assertEquals("k1", q.entetes["Idempotency-Key"])
        val c = Json.parseToJsonElement(q.corps!!).jsonObject
        assertEquals("e1", c["eleve_id"]!!.jsonPrimitive.content)
        assertEquals("false", c["confidentiel"]!!.jsonPrimitive.content)
    }

    @Test
    fun l_issue_secours_porte_le_numero_les_autres_non() = runTest {
        assertNull(Sante.erreurIssue("retour_classe", null))
        assertNull(Sante.erreurIssue("secours", "15"))
        assertNotNull(Sante.erreurIssue("secours", null))
        assertNotNull(Sante.erreurIssue("secours", "17"))
        assertNotNull(Sante.erreurIssue("retour_classe", "15"))
        assertNotNull(Sante.erreurIssue("domicile", null), "la remise se fait sur le web")
        assertEquals(null, Sante.corpsIssue("retour_classe", "15").secoursNumero)
        assertEquals("15", Sante.corpsIssue("secours", "15").secoursNumero)
        val s = FauxServeur(mapOf("POST /sante/mouvements/m1/issue" to ReponseHttp(200, """{"id":"m1","eleve_id":"e1","issue":"secours"}""")))
        client(s).poserIssue("m1", Sante.corpsIssue("secours", "15"))
        val c = Json.parseToJsonElement(s.recues.single().corps!!).jsonObject
        assertEquals("secours", c["issue"]!!.jsonPrimitive.content)
        assertEquals("15", c["secours_numero"]!!.jsonPrimitive.content)
    }

    @Test
    fun les_issues_graves_demandent_une_confirmation() {
        assertFalse(Sante.issueGrave("retour_classe"))
        assertTrue(Sante.issueGrave("secours") && Sante.issueGrave("parti_sans_autorisation") && Sante.issueGrave("non_arrive"))
        assertTrue(Sante.ISSUES.all { Sante.libelleIssue(it) != it })
        assertTrue(Sante.intentionIssue("m1", IssueBody("secours", "15")) != Sante.intentionIssue("m1", IssueBody("secours", "18")))
        assertTrue(Sante.intentionArrivee(ArriveeBody("e1")) != Sante.intentionArrivee(ArriveeBody("e1", true)))
    }

    @Test
    fun le_pai_d_un_eleve_sans_pai_est_nul_et_un_pai_se_lit() = runTest {
        val sans = FauxServeur(mapOf("GET /sante/eleves/e1/pai-v2" to ReponseHttp(200, "null")))
        assertNull(client(sans).paiDeLEleve("e1"))
        val pai = """{"id":"p1","eleve_id":"e1","etat":"en_vigueur","origine":"autre_etablissement","version_en_vigueur":1,"du":"2026-09-01","au":null,
            "echeance":"2027-06-30","lecture":"titulaire","soins_suspendus":false,"couvert_jusqu":null,
            "versions":[{"version":2,"statut":"a_signer","sorties":"a_preciser","ordonnance_requise":true,"medecin_externe":false,"reprise":false,"consignes":[],
              "empreinte":"abc","empreinte_verifiee":true,"cree_le":"2026-12-01T10:00:00Z","signatures":[{"partie":"medecin","mode":"s2","signe_le":"2026-12-02T10:00:00Z","signataire_nom":null,"moi":false}],
              "manquantes":["titulaire"]},
              {"version":1,"statut":"en_vigueur","sorties":"avec_nuitee","ordonnance_requise":false,"medecin_externe":false,"reprise":false,"consignes":[],"empreinte":"def","empreinte_verifiee":true,"cree_le":"2026-09-01T10:00:00Z","signatures":[],"manquantes":[]}],
            "oppositions":null,"formations":null,"reconductions":null}"""
        val s = FauxServeur(mapOf("GET /sante/eleves/e1/pai-v2" to ReponseHttp(200, pai)))
        val p = client(s).paiDeLEleve("e1")!!
        assertEquals("En vigueur", Sante.libelleEtatPai(p.etat))
        val v = Sante.versionAffichee(p)!!
        assertEquals(2, v.version)
        assertEquals(listOf("Responsable légal"), Sante.manquantes(v))
        assertEquals("Médecin", Sante.libellePartie(v.signatures.single().partie))
    }

    @Test
    fun le_registre_des_pai_decode_et_signale_ce_qui_demande_une_action() = runTest {
        val s = FauxServeur(mapOf("GET /sante/pai-v2/registre" to ReponseHttp(200,
            """[{"id":"p1","eleve_id":"e1","nom":"Durand","prenom":"Léa","classe":"6A","etat":"en_vigueur","origine":"x","version_en_vigueur":1,"version_a_signer":2,"echeance":"2027-06-30",
               "ordonnance_requise":true,"couvert_jusqu":null,"oppositions_ouvertes":0,"a_regulariser":false,"soins_suspendus":false},
              {"id":"p2","eleve_id":"e2","nom":"Martin","prenom":"Tom","classe":null,"etat":"en_vigueur","origine":"x","version_en_vigueur":1,"version_a_signer":null,"echeance":null,
               "ordonnance_requise":false,"a_regulariser":false,"soins_suspendus":false}]""")))
        val r = client(s).registrePai()
        assertEquals(2, r.size)
        assertTrue(Sante.aTraiter(r[0]))
        assertFalse(Sante.aTraiter(r[1]))
    }

    @Test
    fun les_chemins_de_sante_sont_hors_cache() {
        assertEquals("/sante/", Sante.PREFIXE_CHEMINS)
    }

    private fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)

    @Test
    fun l_infirmerie_se_montre_a_qui_saisit_le_registre_et_le_pai_aux_eleves_et_familles() {
        val inf = Capacites.espacePour(me("infirmerie"), listOf(Droit("sante.registre.saisir", "etablissement")))
        assertTrue(inf.contient(Sante.MODULE_INFIRMERIE))
        assertFalse(inf.contient(Sante.MODULE_PAI))
        val prof = Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes")))
        assertFalse(prof.contient(Sante.MODULE_INFIRMERIE), "un professeur n'a pas la file de l'infirmerie")
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Sante.MODULE_PAI))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(Sante.MODULE_PAI))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Sante.MODULE_INFIRMERIE))
        assertEquals(Module.PROFIL, inf.modules.last())
    }
}
