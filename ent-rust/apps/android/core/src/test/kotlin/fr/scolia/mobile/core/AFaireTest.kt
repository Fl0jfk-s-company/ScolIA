package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « À faire » (socle 29) : liste, action en deux gestes, files des personnels. */
class AFaireTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val liste = """{"taches":[
      {"id":"t1","nature":"autorisation","titre":"Sortie au musée","eleve_id":"e1","eleve_prenom":"Léa","priorite":"due","etat":"ouverte","echeance_le":"2026-03-05T10:00:00Z","nouveau":true,"action":{"type":"carte","libelle":"Répondre"},"annee":null},
      {"id":"t2","nature":"document","titre":"Fiche à compléter","eleve_id":null,"eleve_prenom":null,"priorite":"a_faire","etat":"en_attente","echeance_le":null,"nouveau":false,"action":{"type":"lien","libelle":"Ouvrir la fiche","lien":"/fiche"},"annee":null}],
      "groupes":[],"compteur":2,"mention":null}"""

    @Test
    fun module_pour_tous_les_profils() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_A_FAIRE))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_A_FAIRE))
        assertTrue(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_A_FAIRE))
    }

    @Test
    fun liste_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /afaire" to ReponseHttp(200, liste)))
        val l = client(s).aFaire()
        assertEquals("2 choses à faire", AFaire.resume(l))
        assertEquals("À rendre · Léa · avant le 05/03/2026 · nouveau", AFaire.detail(l.taches[0]))
        assertEquals("À faire · en attente", AFaire.detail(l.taches[1]))
        assertTrue(AFaire.estCarte(l.taches[0]))
        assertFalse(AFaire.estCarte(l.taches[1]))
        assertEquals("Ouvrir la fiche", AFaire.libelleLien(l.taches[1]))
        assertNull(AFaire.libelleLien(l.taches[0]))
        assertEquals("Rien à faire pour le moment.", AFaire.resume(AFaireListe()))
    }

    @Test
    fun apercu_puis_confirmation_explicite() = runTest {
        val ap = """{"tache_id":"t1","texte":"Vous autorisez la sortie.","champs":[{"code":"decision","libelle":"Votre réponse","obligatoire":true,"choix":["accepte","refuse"]}]}"""
        val s = FauxServeur(mapOf(
            "POST /afaire/t1/apercu" to ReponseHttp(200, ap),
            "POST /afaire/t1/executer" to ReponseHttp(200, """{"fait":true,"message":"Réponse enregistrée."}"""),
        ))
        val a = client(s).apercuAFaire("t1")
        // Sans choix, on ne peut pas confirmer ; un choix hors liste est refusé.
        assertFalse(AFaire.peutConfirmer(a, null, ""))
        assertFalse(AFaire.peutConfirmer(a, "peut-etre", ""))
        assertTrue(AFaire.peutConfirmer(a, "accepte", ""))
        val corps = AFaire.execution(a, "accepte", "")
        assertEquals(ExecutionAFaire(true, null, "accepte"), corps)
        assertTrue(client(s).executerAFaire("t1", corps).fait)
    }

    @Test
    fun files_prendre_et_relacher() = runTest {
        val tuiles = """{"tuiles":[{"code":"secretariat","libelle":"Secrétariat","origine":"afaire","ouvertes":3,"en_retard":1,"prises_par_moi":1,"prises_par_autres":1,"plus_ancienne":null,"lien":null}]}"""
        val file = """{"code":"secretariat","libelle":"Secrétariat","deux_niveaux":false,"peut_reattribuer":false,"collegues":[],"taches":[
          {"id":"a","nature":"n","titre":"Certificat","eleve_prenom":"Léa","priorite":"due","etat":"ouverte","echeance_le":null,"prises":[],"prepare_par":null,"action":null},
          {"id":"b","nature":"n","titre":"Dérogation","eleve_prenom":null,"priorite":"a_faire","etat":"prise","echeance_le":null,"prises":[{"par_moi":true,"par":"Moi","niveau":"decider","depuis":"2026-01-01T00:00:00Z","jusqu_a":"2026-01-02T00:00:00Z"}],"prepare_par":null,"action":null},
          {"id":"c","nature":"n","titre":"Bourse","eleve_prenom":null,"priorite":"a_faire","etat":"prise","echeance_le":null,"prises":[{"par_moi":false,"par":"Camille D.","niveau":"decider","depuis":"2026-01-01T00:00:00Z","jusqu_a":"2026-01-02T00:00:00Z"}],"prepare_par":null,"action":null}]}"""
        val s = FauxServeur(mapOf(
            "GET /afaire/files" to ReponseHttp(200, tuiles),
            "GET /afaire/files/secretariat" to ReponseHttp(200, file),
            "POST /afaire/a/prendre" to ReponseHttp(204, ""),
            "POST /afaire/b/relacher" to ReponseHttp(204, ""),
        ))
        val t = client(s).mesFilesAFaire().tuiles.single()
        assertEquals("3 ouvertes · 1 en retard · 1 pour moi · 1 chez un collègue", AFaire.resumeTuile(t))
        val f = client(s).fileAFaire("secretariat")
        val (a, b, c) = f.taches
        assertTrue(AFaire.peutPrendre(a)); assertFalse(AFaire.peutRelacher(a))
        assertTrue(AFaire.peutRelacher(b)); assertFalse(AFaire.peutPrendre(b))
        assertFalse(AFaire.peutPrendre(c)); assertFalse(AFaire.peutRelacher(c))
        assertEquals("Personne", AFaire.prise(a))
        assertEquals("Vous", AFaire.prise(b))
        assertEquals("À rendre · Léa · Personne", AFaire.detailFile(a))
        client(s).prendreAFaire("a")
        client(s).relacherAFaire("b")
    }
}
